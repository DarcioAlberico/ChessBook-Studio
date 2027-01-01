//! The calls about drawing positions.

use super::fontdiag::{self, Css, DEFAULT_CSS_CLASS, FontDiagramOptions};
use super::fontembed::installed_families;
use super::fontprofile::{available_profiles, load_profile, user_profile_dir};
use super::pieces::{PIECE_KEYS, SQUARE_SIZE, piece_shapes};
use super::svg::{RenderOptions, num, render_svg, shape_svg};
use crate::board::STARTING_FEN;
use crate::error::Result;
use crate::json::{Get, Map, Value, json};

pub fn call(name: &str, request: &Value) -> Option<Result<Value>> {
    Some(match name {
        "render_diagram" => render_diagram(request),
        "piece_set" => piece_set(request),
        "font_profiles" => Ok(font_profiles()),
        "font_sample" => font_sample(request),
        _ => return None,
    })
}

/// Option names this core does not know are listed rather than refused, so that
/// a newer interface with an older core loses an option and not the diagram.
fn render_diagram(request: &Value) -> Result<Value> {
    let supplied = request.entries("options");
    let mut ignored: Vec<&String> =
        supplied.keys().filter(|key| !RenderOptions::FIELDS.contains(&key.as_str())).collect();
    ignored.sort_unstable();
    let options = RenderOptions::from_value(request.field("options"));
    let mut reply = render_svg(&request.text("fen"), &options)?.to_value();
    if !ignored.is_empty() {
        reply["ignored_options"] = json!(ignored);
    }
    Ok(reply)
}

/// The piece drawings, one SVG each: the board on screen shows the very drawing
/// the book will have.
fn piece_set(request: &Value) -> Result<Value> {
    let light = request.filled("light", "#ffffff");
    let dark = request.filled("dark", "#000000");
    let outline = request.filled("outline", "#000000");
    let mut drawings = Map::new();
    for letter in PIECE_KEYS {
        let shapes = piece_shapes(letter.encode_utf8(&mut [0; 4]))?;
        for (symbol, fill, detail) in
            [(letter, &light, &outline), (letter.to_ascii_lowercase(), &dark, &light)]
        {
            let body: String = shapes.iter().map(|shape| shape_svg(shape, detail)).collect();
            let size = num(SQUARE_SIZE);
            let drawing = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}"><g fill="{fill}" stroke="{outline}" stroke-width="1.4" stroke-linejoin="round">{body}</g></svg>"#
            );
            drawings.insert(symbol.to_string(), drawing.into());
        }
    }
    Ok(json!({"square_size": SQUARE_SIZE, "pieces": drawings}))
}

/// Every profile, and whether its font is on this machine. A broken profile is
/// listed with its problem: dropping it would send somebody looking for a font
/// that was never going to load.
fn font_profiles() -> Value {
    let installed = installed_families();
    let user_dir = user_profile_dir().to_string_lossy().into_owned();
    let mut origins: Vec<_> = available_profiles().into_iter().collect();
    origins.sort_by(|(one, _), (other, _)| one.cmp(other));
    let profiles: Vec<Value> = origins
        .into_iter()
        .map(|(identifier, origin)| {
            // One that came with the program is in no file.
            let path = origin.path().map(|path| path.to_string_lossy().into_owned());
            let path = path.unwrap_or_default();
            match load_profile(&identifier) {
                Ok(profile) => json!({
                    "id": identifier,
                    "path": path,
                    "display_name": profile.display_name,
                    "family": profile.family,
                    "license": profile.license,
                    "bundled": profile.bundled,
                    "symbol_encoded": profile.symbol_encoded,
                    "source_file": profile.source_file,
                    "installed": installed.contains(&profile.family.to_lowercase()),
                    "user": path.starts_with(&user_dir),
                }),
                Err(error) => {
                    let problem = format!("{}: {}", error.kind, error.message);
                    json!({"id": identifier, "path": path, "error": problem})
                }
            }
        })
        .collect();
    json!({"profiles": profiles, "user_dir": user_dir})
}

/// One position in one font, by the real renderer: a profile whose squares are
/// wrong looks wrong here, before a book is built with it.
fn font_sample(request: &Value) -> Result<Value> {
    let options = FontDiagramOptions {
        profile: request.filled("profile", "chessmerida"),
        border: request.filled("border", "thin"),
        orientation: request.filled("orientation", "white"),
        ..FontDiagramOptions::default()
    };
    let fen = request.filled("fen", STARTING_FEN);
    let diagram = fontdiag::render_font_diagram(&fen, &options)?;
    Ok(json!({
        "xhtml": diagram.to_xhtml(DEFAULT_CSS_CLASS),
        "css": fontdiag::css_for_profile(&diagram.profile, Css::default()),
        "family": diagram.profile.family,
        "alt_text": diagram.alt_text,
    }))
}
