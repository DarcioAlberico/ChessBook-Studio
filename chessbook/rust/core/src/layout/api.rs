//! The `layout.*` calls.

use super::basic::{self, BookOptions};
use super::book::{self, BookSpec};
use super::cache::{self, BuildCache, GameFacts};
use super::epub::{self, BookFile, Data, EpubBuilder, Files};
use super::export::{self, Assets};
use super::indexes::{self, Aliases, IndexEntry};
use super::package::{self, Payload, Role};
use super::placeholder::{self, Filled};
use super::recover;
use super::templates::{BASE_CSS, ChapterRule, TEMPLATES};
use super::typeset::{Renderer, TypesetOptions, typeset_game};
use crate::api::{bytes_arg, bytes_value};
use crate::base64;
use crate::core::game::{Game, Texts};
use crate::error::Result;
use crate::json::{Get, Map, Value, json, text_of};
use crate::render::svg::RenderOptions;

/// Runs a call; `None` when this area has no such function.
pub fn call(function: &str, args: &Value) -> Option<Result<Value>> {
    let game = || Game::from_value(args.field("game"));
    let games = || args.list("games").iter().map(Game::from_value).collect::<Vec<Game>>();
    let number = |key: &str| usize::try_from(args.integer(key, 0)).unwrap_or(0);
    Some(match function {
        "constants" => Ok(json!({
            "stylesheet": basic::STYLESHEET,
            "diagram_modes": basic::DiagramMode::ALL.map(basic::DiagramMode::name),
            "index_kinds": indexes::INDEX_KINDS,
            "base_css": BASE_CSS,
            "cache_version": cache::CACHE_VERSION,
            "cache_inputs_version": book::CACHE_INPUTS_VERSION,
        })),
        "templates" => Ok(TEMPLATES
            .iter()
            .map(|template| {
                let mut value = template.to_value();
                value["stylesheet"] = json!(template.stylesheet);
                value
            })
            .collect()),
        "group" => ChapterRule::from_value(args.field("rule"))
            .group(&games())
            .map(|chapters| chapters.iter().map(|chapter| json!(chapter)).collect()),

        // -- one game
        "game_to_xhtml" => BookOptions::from_value(args.field("options")).and_then(|options| {
            let mut diagrams = Texts::new();
            let (html, placed) =
                basic::game_to_xhtml(&game(), number("number"), &options, &mut diagrams)?;
            Ok(json!({"html": html, "placed": placed, "diagrams": diagrams}))
        }),
        "typeset_game" => typeset(args, &game(), number("number")),
        "game_digest" => Ok(json!(cache::game_digest(&game()))),
        "game_facts" => Ok(GameFacts::derive(&game()).to_value()),

        // -- a book
        "build_book" => BookOptions::from_value(args.field("options")).and_then(|options| {
            let book = basic::build_book(&games(), &options)?;
            Ok(json!({
                "files": files_value(&book.files),
                "game_count": book.game_count,
                "diagram_count": book.diagram_count,
                "unique_diagrams": book.unique_diagrams,
                "embedded_fonts": book.embedded_fonts,
                "warnings": book.warnings,
            }))
        }),
        "build" => build(args, games()),
        "load_cache" => Ok(BuildCache::load(&args.text("path")).to_value()),
        "save_cache" => {
            let cache = BuildCache::from_value(args.field("cache"));
            cache.save(&args.text("path")).map(|()| Value::Null)
        }
        "build_index" => {
            let (kind, title) = (args.text("kind"), args.text("title"));
            entries(args, &games()).map(|entries| {
                let hrefs = args.field("hrefs");
                json!(indexes::page(&kind, &title, &entries, &|number| href(hrefs, number)))
            })
        }
        "index_entries" => entries(args, &games())
            .map(|entries| entries.iter().map(IndexEntry::to_value).collect()),
        "index_entry_html" => {
            let entry = IndexEntry::from_value(args.field("entry"));
            Ok(json!(entry.to_html(&|number| href(args.field("hrefs"), number))))
        }

        // -- the package
        "media_type_for" => Ok(json!(epub::media_type_for(&args.text("href")))),
        "manifest_id" => Ok(json!(BookFile::new(args.text("href"), Vec::new()).manifest_id())),
        "build_epub" => book_files(args).map(|files| {
            let mut builder =
                EpubBuilder::new(&args.text("title"), &args.text("author"), &args.text("language"));
            builder.identifier = args.text("identifier");
            builder.files = files;
            let (files, diagrams) = builder.build();
            json!({
                "files": files_value(&files),
                "diagrams": [diagrams.total, diagrams.described],
            })
        }),
        "audit_diagrams" => book_files(args).map(|files| {
            let diagrams = epub::audit_diagrams(&files);
            json!([diagrams.total, diagrams.described])
        }),

        // -- chapters of a book that is open
        "fill_placeholders" => {
            let options = RenderOptions::from_value(args.field("options"));
            placeholder::fill(&args.text("text"), &options)
                .map(|filled| filled.map_or(Value::Null, filled_value))
        }
        "append_diagram" => {
            let options = RenderOptions::from_value(args.field("options"));
            placeholder::append(&args.text("text"), &args.text("fen"), &options).map(filled_value)
        }
        "is_protected" => Ok(json!(recover::is_protected(&args.text("text")))),
        "restore_headers" => Ok(json!(recover::restore_headers(&args.text("text")))),
        "restore_diagrams" => {
            let redrawn = recover::restore_diagrams(&args.text("text"));
            Ok(json!({"text": redrawn.text, "placed": redrawn.placed, "css": redrawn.css}))
        }

        // -- files of a book that is open
        "file_role" => Ok(json!(Role::of(&args.text("path")).name())),
        "place_file" => bytes_arg(args, "data").map(|data| {
            package::place(&args.text("href"), &data).map_or(Value::Null, |file| {
                json!({
                    "path": file.path,
                    "media_type": file.media_type,
                    "data": payload_value(file.payload),
                })
            })
        }),
        "import_payload" => bytes_arg(args, "data")
            .map(|data| payload_value(package::import_payload(&args.text("href"), data))),
        "safe_id" => Ok(json!(package::manifest_id(&args.text("name")))),
        "declared_licences" => Ok(json!(package::declared_licences(&args.text("text")))),

        // -- exports
        "count_sections" => files_arg(args).map(|files| json!(export::count_sections(&files))),
        "assemble" => files_arg(args).map(|files| {
            let place = if args.flag("inline") { Assets::Inline } else { Assets::Beside };
            let (title, language) = (args.text("title"), args.text("language"));
            let with_print_css = args.flag("include_print_css");
            let (html, used) = export::assemble(&files, &title, &language, with_print_css, place);
            json!([html, files_value(&used)])
        }),
        "html_folder" => files_arg(args).map(|files| {
            files_value(&export::html_folder(&files, &args.text("title"), &args.text("language")))
        }),
        _ => return None,
    })
}

pub(super) fn files_value(files: &Files) -> Value {
    let files = files.iter().map(|(name, data)| (name.clone(), bytes_value(data)));
    Value::Object(files.collect())
}

fn payload_value(payload: Payload) -> Value {
    match payload {
        Payload::Text(text) => text.into(),
        Payload::Bytes(data) => bytes_value(&data),
    }
}

fn filled_value(filled: Filled) -> Value {
    let drawings: Map<String, Value> =
        filled.drawings.into_iter().map(|(name, drawing)| (name, drawing.svg.into())).collect();
    json!({
        "text": filled.text,
        "placed": filled.placed,
        "unreadable": filled.unreadable,
        "drawings": drawings,
    })
}

/// The bytes of a file, which callers may also give as text.
fn data_of(value: &Value) -> Result<Data> {
    match value.field("$bytes") {
        Value::String(encoded) => Ok(base64::decode(encoded)?.into()),
        _ => Ok(text_of(value).into()),
    }
}

fn files_arg(args: &Value) -> Result<Files> {
    let read = |(name, data): (String, Value)| Ok((name, data_of(&data)?.into_bytes()));
    args.entries("files").into_iter().map(read).collect()
}

fn book_files(args: &Value) -> Result<Vec<BookFile>> {
    args.list("files")
        .iter()
        .map(|file| {
            Ok(BookFile {
                href: file.text("href"),
                data: data_of(file.field("data"))?,
                media_type: file.text("media_type"),
                in_spine: file.flag("in_spine"),
                properties: file.text("properties"),
            })
        })
        .collect()
}

/// A game's address: the one the caller gave for its number, or the usual one.
fn href(hrefs: &Value, number: usize) -> String {
    match hrefs.field(&number.to_string()) {
        Value::Null => indexes::default_href(number),
        href => text_of(href),
    }
}

fn entries(args: &Value, games: &[Game]) -> Result<Vec<IndexEntry>> {
    let aliases: Aliases = args
        .entries("aliases")
        .iter()
        .map(|(name, all)| {
            (name.clone(), all.as_array().into_iter().flatten().map(text_of).collect())
        })
        .collect();
    let facts: Option<Vec<GameFacts>> = args
        .field("facts")
        .as_array()
        .map(|facts| facts.iter().map(GameFacts::from_value).collect());
    let derive = args.flag_or("derive_themes", true);
    indexes::entries(&args.text("kind"), games, &aliases, derive, facts.as_deref())
}

/// Sets a game. The caller draws its own diagrams, so each one's place in the
/// markup is held by its number between two NULs, which no text can contain.
fn typeset(args: &Value, game: &Game, number: usize) -> Result<Value> {
    let options = TypesetOptions::from_value(args.field("options"));
    let mut drawn = 0;
    let mut hold = |_: &str| {
        drawn += 1;
        Ok(format!("\0{}\0", drawn - 1))
    };
    let renderer: Option<Renderer> = if args.flag("diagrams") { Some(&mut hold) } else { None };
    let done = typeset_game(game, number, &options, renderer)?;
    Ok(json!({
        "html": done.html,
        "diagram_fens": done.diagram_fens,
        "move_count": done.move_count,
        "variation_count": done.variation_count,
        "deepest_variation": done.deepest_variation,
    }))
}

/// Builds a book. The cache comes in whole and goes back as what changed.
fn build(args: &Value, mut games: Vec<Game>) -> Result<Value> {
    let spec = BookSpec::from_project(args.field("spec"))?;
    let known = args.entries("cache");
    let has_cache = args.field("cache").is_object();
    let mut cache = has_cache.then(|| BuildCache::from_entries(&known));
    let result = book::build(&mut games, &spec, cache.as_mut())?;
    let mut reply = report(&result);
    reply["files"] = files_value(&result.files);
    reply["games"] = games.iter().map(|game| json!([game.eco, game.opening_name])).collect();
    reply["cache"] = json!(cache.map(|cache| {
        let entries = cache.entries.iter();
        let added: Map<String, Value> = entries
            .clone()
            .filter(|(key, _)| !known.contains_key(*key))
            .map(|(key, entry)| (key.clone(), entry.to_value()))
            .collect();
        json!({"added": added, "live": entries.map(|(key, _)| key).collect::<Vec<_>>()})
    }));
    Ok(reply)
}

/// What a build has to say for itself, but for the files.
pub(super) fn report(book: &book::BuiltBook) -> Value {
    json!({
        "files": null,
        "game_count": book.game_count,
        "chapter_count": book.chapter_count,
        "diagram_count": book.diagram_count,
        "unique_diagrams": book.unique_diagrams,
        "index_count": book.index_count,
        "embedded_fonts": book.embedded_fonts,
        "warnings": book.warnings,
        "cache_stats": book.cache_stats,
    })
}
