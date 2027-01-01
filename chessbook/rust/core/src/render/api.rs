//! The `render.*` calls.

use std::path::Path;

use super::fontdiag::{self, Css, FontDiagramOptions};
use super::fontembed::{self, EmbeddedFont};
use super::fontprofile::{self, FontProfile};
use super::pieces;
use super::svg::{self, RenderOptions};
use super::xmltext::xml_escape;
use crate::api::bytes_value;
use crate::board::Board;
use crate::error::Result;
use crate::json::{Get, Value, json, text_of};

/// Runs a call; `None` when this area has no such function.
pub fn call(function: &str, args: &Value) -> Option<Result<Value>> {
    let options = || RenderOptions::from_value(args.field("options"));
    let font_options = || FontDiagramOptions::from_value(args.field("options"));
    let profile = || FontProfile::from_value(args.field("profile"));
    Some(match function {
        "xml_escape" => Ok(json!(xml_escape(&args.text("text")))),
        "piece_shapes" => pieces::piece_shapes(&args.text("piece"))
            .map(|shapes| shapes.iter().map(pieces::Shape::to_value).collect()),

        // -- svg
        "render_svg" => svg::render_svg(&args.text("fen"), &options()).map(|svg| svg.to_value()),
        "svg_cache_key" => Ok(json!(options().cache_key(&args.text("fen")))),
        "describe_position" => {
            Board::from_fen(&args.text("fen")).map(|board| json!(svg::describe_position(&board)))
        }

        // -- font diagrams
        "render_font_diagram" => fontdiag::render_font_diagram(&args.text("fen"), &font_options())
            .map(|diagram| {
                json!({
                    "rows": diagram.rows,
                    "fen": diagram.fen,
                    "profile": diagram.profile.to_value(),
                    "cache_key": diagram.cache_key,
                    "alt_text": diagram.alt_text,
                })
            }),
        "font_cache_key" => Ok(json!(font_options().cache_key(&args.text("fen")))),
        "font_diagram_xhtml" => Ok(json!(fontdiag::rows_to_xhtml(
            &args.texts("rows"),
            &args.text("alt_text"),
            &args.text("css_class")
        ))),
        "css_for_profile" => profile().map(|profile| {
            let css = Css {
                font_href: &args.text("font_href"),
                css_class: &args.text("css_class"),
                square_em: args.number("square_em", 1.0),
                square_mm: args.number("square_mm", 0.0),
                border: &args.text("border"),
            };
            json!(fontdiag::css_for_profile(&profile, css))
        }),

        // -- font files
        "set_profile_dir" => {
            fontprofile::set_builtin_dir(&args.text("path"));
            Ok(Value::Null)
        }
        "user_profile_dir" => {
            Ok(json!(fontprofile::user_profile_dir().to_string_lossy().into_owned()))
        }
        "available_profiles" => Ok(fontprofile::available_profiles()
            .into_iter()
            .filter_map(|(name, origin)| {
                Some((name, json!(origin.path()?.to_string_lossy().into_owned())))
            })
            .collect()),
        "load_profile" => {
            fontprofile::load_profile(&args.text("identifier")).map(|profile| profile.to_value())
        }
        "check_profile" => profile().map(|profile| profile.to_value()),
        "find_font_file" => profile().map(|profile| {
            let found = fontembed::find_font_file(&profile, &args.texts("extra_dirs"));
            json!(found.map(|path| path.to_string_lossy().into_owned()))
        }),
        "profile_character_set" => profile()
            .map(|profile| json!(fontembed::profile_character_set(&profile, &args.text("border")))),
        "subset_font" => fontembed::subset_font(
            Path::new(&args.text("path")),
            &args.text("characters"),
            args.flag("symbol_encoded"),
            &args.text("family"),
        )
        .map(font_value),
        "figurine_font" => profile().and_then(|profile| {
            let letters = args.entries("letters");
            let letters = letters.iter().map(|(key, value)| (key.clone(), text_of(value)));
            let path = args.text("path");
            let family = args.text("family");
            fontembed::figurine_font(&profile, Path::new(&path), &letters.collect(), &family)
                .map(font_value)
        }),
        _ => return None,
    })
}

fn font_value(font: EmbeddedFont) -> Value {
    json!({
        "data": bytes_value(&font.data),
        "family": font.family,
        "basename": font.basename,
        "characters": font.characters,
        "original_bytes": font.original_bytes,
    })
}
