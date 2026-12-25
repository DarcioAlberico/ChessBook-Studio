//! FEN to a diagram set in a chess font.
//!
//! Where `svg` draws a picture, this writes text: eight lines of characters in
//! a font whose glyphs are chess squares. It scales with the reader's type size
//! and costs a couple of hundred bytes. The risk is a reader that ignores
//! `@font-face` and shows the raw characters, which is why SVG is the default
//! and the stylesheet can swap between the two.

use super::fontprofile::{FontProfile, load_profile};
use super::svg::{board_to_draw, describe_position, short_description, short_hash};
use super::xmltext::xml_escape;
use crate::board::square;
use crate::error::Result;
use crate::json::{self, Get, Value, json};
use crate::pystr;

pub const DEFAULT_CSS_CLASS: &str = "cb-font-board";

#[derive(Clone, Debug, PartialEq)]
pub struct FontDiagramOptions {
    pub profile: String,
    /// `white` or `black`: the side at the bottom.
    pub orientation: String,
    /// A frame of the profile, or `none`.
    pub border: String,
    /// The side of a square, in the reader's own type size.
    pub square_em: f64,
    pub caption: String,
}

impl Default for FontDiagramOptions {
    fn default() -> Self {
        FontDiagramOptions {
            profile: "chessmerida".into(),
            orientation: "white".into(),
            border: "thin".into(),
            square_em: 1.0,
            caption: String::new(),
        }
    }
}

impl FontDiagramOptions {
    pub fn from_value(data: &Value) -> FontDiagramOptions {
        let house = FontDiagramOptions::default();
        let text = |key: &str, default: String| match data.get(key) {
            Some(value) => json::text_of(value),
            None => default,
        };
        FontDiagramOptions {
            profile: text("profile", house.profile),
            orientation: text("orientation", house.orientation),
            border: text("border", house.border),
            square_em: data.number("square_em", 1.0),
            caption: text("caption", house.caption),
        }
    }

    pub fn cache_key(&self, fen: &str) -> String {
        short_hash(&format!(
            "{fen}|{}|{}|{}|{}",
            self.profile,
            self.orientation,
            self.border,
            pystr::general(self.square_em)
        ))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FontDiagram {
    pub rows: Vec<String>,
    pub fen: String,
    pub profile: FontProfile,
    pub cache_key: String,
    pub alt_text: String,
}

impl FontDiagram {
    /// Each rank is an element of its own, so that a stylesheet controls the
    /// leading exactly: a stray pixel of it draws a white grid on the board.
    pub fn to_xhtml(&self, css_class: &str) -> String {
        rows_to_xhtml(&self.rows, &self.alt_text, css_class)
    }

    pub fn to_value(&self) -> Value {
        let mut characters: Vec<char> = self.rows.iter().flat_map(|row| row.chars()).collect();
        characters.sort_unstable();
        characters.dedup();
        json!({
            "rows": self.rows,
            "text": self.rows.join("\n"),
            "fen": self.fen,
            "profile": self.profile.identifier,
            "font_family": self.profile.family,
            "cache_key": self.cache_key,
            "alt_text": self.alt_text,
            "characters": characters.into_iter().map(String::from).collect::<Vec<_>>(),
        })
    }
}

pub fn rows_to_xhtml(rows: &[String], alt_text: &str, css_class: &str) -> String {
    let lines: String = rows
        .iter()
        .map(|row| format!(r#"<span class="cb-rank">{}</span>"#, xml_escape(row)))
        .collect();
    let label = xml_escape(alt_text);
    format!(r#"<div class="{css_class}" role="img" aria-label="{label}">{lines}</div>"#)
}

/// Writes a position as rows of chess-font characters.
pub fn render_font_diagram(fen: &str, options: &FontDiagramOptions) -> Result<FontDiagram> {
    let (board, normalized) = board_to_draw(fen)?;
    let profile = load_profile(&options.profile)?;
    let flipped = options.orientation == "black";

    let mut rows = Vec::with_capacity(10);
    for row in 0..8 {
        let rank = if flipped { row } else { 7 - row };
        let mut line = String::new();
        for column in 0..8 {
            let file = if flipped { 7 - column } else { column };
            let piece = board.piece_at(square(file, rank)).map(|piece| piece.symbol());
            // a1 is dark.
            line.push_str(profile.square(piece, (file + rank) % 2 == 1)?);
        }
        rows.push(line);
    }
    if let Some(frame) = profile.border_style(&options.border) {
        let part = |role: &str| {
            frame
                .get(role)
                .map(String::as_str)
                .ok_or_else(|| crate::error::Error::new("KeyError", pystr::repr(role)))
        };
        let edge = |left, middle, right| -> Result<String> {
            Ok(format!("{}{}{}", part(left)?, part(middle)?.repeat(8), part(right)?))
        };
        let (left, right) = (part("left")?, part("right")?);
        rows = rows.iter().map(|row| format!("{left}{row}{right}")).collect();
        rows.insert(0, edge("top_left", "top", "top_right")?);
        rows.push(edge("bottom_left", "bottom", "bottom_right")?);
    }

    Ok(FontDiagram {
        rows,
        cache_key: options.cache_key(&normalized),
        fen: normalized,
        profile,
        alt_text: format!(
            "{}. {}",
            short_description(&board, &options.caption),
            describe_position(&board)
        ),
    })
}

/// What sizes a font diagram.
#[derive(Clone, Copy, Debug)]
pub struct Css<'a> {
    pub font_href: &'a str,
    pub css_class: &'a str,
    pub square_em: f64,
    /// Board width in millimetres; zero leaves the diagram to `square_em`.
    pub square_mm: f64,
    pub border: &'a str,
}

impl Default for Css<'_> {
    fn default() -> Self {
        Css {
            font_href: "",
            css_class: DEFAULT_CSS_CLASS,
            square_em: 1.0,
            square_mm: 0.0,
            border: "",
        }
    }
}

/// The stylesheet a font diagram needs.
///
/// `line-height` must equal the height of a square, or white bands appear
/// between the ranks; `white-space: pre` keeps the spaces that are the light
/// squares. A width in millimetres makes the diagram as wide as the SVG of the
/// same position: it spans ten characters with a frame and eight without.
pub fn css_for_profile(profile: &FontProfile, css: Css) -> String {
    let Css { font_href, css_class, square_em, square_mm, border } = css;
    let family = &profile.family;
    let face = if font_href.is_empty() {
        String::new()
    } else {
        format!(
            "@font-face {{\n  font-family: \"{family}\";\n  src: url(\"{font_href}\");\n  \
             font-weight: normal;\n  font-style: normal;\n}}\n\n"
        )
    };
    let columns = if profile.border_style(border).is_some_and(|frame| !frame.is_empty()) {
        10.0
    } else {
        8.0
    };
    let size = if square_mm > 0.0 {
        pystr::general(square_mm / columns) + "mm"
    } else {
        pystr::general(square_em) + "em"
    };
    let line_height = pystr::general(profile.line_height);
    let letter_spacing = pystr::general(profile.letter_spacing);
    format!(
        "{face}.{css_class} {{\n  font-family: \"{family}\";\n  font-size: {size};\n  \
         line-height: {line_height};\n  letter-spacing: {letter_spacing}em;\n  \
         white-space: pre;\n  text-align: center;\n  margin: 0.9em auto;\n  \
         font-variant-ligatures: none;\n}}\n.{css_class} .cb-rank {{\n  display: block;\n  \
         line-height: {line_height};\n}}\n"
    )
}
