//! FEN to SVG: a diagram as a picture.
//!
//! Self-contained: no external images, fonts or stylesheets, so that the file
//! survives any EPUB toolchain. Byte-deterministic: the same position and
//! options always give the same bytes, because books are diffed and rebuilt.
//! Described, not just drawn: `<title>`, `<desc>` and the alt text carry the
//! position in words.

use std::fmt::Write;

use super::pieces::{Outline, SQUARE_SIZE, Shape, piece_shapes};
use super::xmltext::xml_escape;
use crate::board::{
    Board, Color, Piece, PieceType, Square, file_of, parse_square, rank_of, square, square_name,
};
use crate::core::fen;
use crate::error::Result;
use crate::hash;
use crate::json::{self, Get, Map, Value, json};
use crate::pystr;

pub const BOARD_SIZE: f64 = SQUARE_SIZE * 8.0;

/// The colour letters of `[%cal]` and `[%csl]` markers.
pub const ARROW_COLOURS: [(char, &str); 4] =
    [('G', "#3f9c35"), ('R', "#c33c3c"), ('Y', "#d6a319"), ('B', "#3c6fc3")];
const DEFAULT_MARK_COLOUR: &str = "#d6a319";

const COORD_MARGIN: f64 = 16.0;
const MARKER_MARGIN: f64 = 15.0;

/// Everything that changes how a diagram looks. The defaults are what a printed
/// chess book sets unless it has a reason not to.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderOptions {
    /// Kept as it was given: 45 and 45.0 draw alike, but name different files
    /// in books that already exist.
    pub size_mm: json::Number,
    /// `white` or `black`: the side at the bottom.
    pub orientation: String,
    pub coordinates: bool,
    /// `marker` or `none`.
    pub side_to_move: String,
    /// `none`, `thin` or `double`.
    pub border: String,
    pub light: String,
    pub dark: String,
    pub piece_light: String,
    pub piece_dark: String,
    pub outline: String,
    pub border_colour: String,
    pub highlights: Vec<String>,
    pub arrows: Vec<String>,
    /// A UCI move, such as `e2e4`.
    pub last_move: String,
    pub caption: String,
    /// Writes both `href` and `xlink:href` on `<use>`. SVG 1.1 requires the
    /// second and SVG 2 the first, and EPUB readers span both generations.
    pub compat_xlink: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            size_mm: json::float_number(45.0),
            orientation: "white".into(),
            coordinates: false,
            side_to_move: "marker".into(),
            border: "thin".into(),
            light: "#F0D9B5".into(),
            dark: "#B58863".into(),
            piece_light: "#FFFFFF".into(),
            piece_dark: "#2B2B2B".into(),
            outline: "#111111".into(),
            border_colour: "#111111".into(),
            highlights: Vec::new(),
            arrows: Vec::new(),
            last_move: String::new(),
            caption: String::new(),
            compat_xlink: true,
        }
    }
}

impl RenderOptions {
    /// The names a request may set.
    pub const FIELDS: [&str; 16] = [
        "size_mm",
        "orientation",
        "coordinates",
        "side_to_move",
        "border",
        "light",
        "dark",
        "piece_light",
        "piece_dark",
        "outline",
        "border_colour",
        "highlights",
        "arrows",
        "last_move",
        "caption",
        "compat_xlink",
    ];

    /// Reads options; whatever is absent keeps its default.
    pub fn from_value(data: &Value) -> RenderOptions {
        let text = |key: &str, default: String| match data.get(key) {
            Some(value) => json::text_of(value),
            None => default,
        };
        let house = RenderOptions::default();
        RenderOptions {
            size_mm: data.field("size_mm").as_number().cloned().unwrap_or(house.size_mm),
            orientation: text("orientation", house.orientation),
            coordinates: data.flag("coordinates"),
            side_to_move: text("side_to_move", house.side_to_move),
            border: text("border", house.border),
            light: text("light", house.light),
            dark: text("dark", house.dark),
            piece_light: text("piece_light", house.piece_light),
            piece_dark: text("piece_dark", house.piece_dark),
            outline: text("outline", house.outline),
            border_colour: text("border_colour", house.border_colour),
            highlights: data.texts("highlights"),
            arrows: data.texts("arrows"),
            last_move: text("last_move", house.last_move),
            caption: text("caption", house.caption),
            compat_xlink: data.flag_or("compat_xlink", true),
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "size_mm": self.size_mm,
            "orientation": self.orientation,
            "coordinates": self.coordinates,
            "side_to_move": self.side_to_move,
            "border": self.border,
            "light": self.light,
            "dark": self.dark,
            "piece_light": self.piece_light,
            "piece_dark": self.piece_dark,
            "outline": self.outline,
            "border_colour": self.border_colour,
            "highlights": self.highlights,
            "arrows": self.arrows,
            "last_move": self.last_move,
            "caption": self.caption,
            "compat_xlink": self.compat_xlink,
        })
    }

    /// How wide the border is, in the units in which a square has
    /// [`SQUARE_SIZE`].
    pub fn border_width(&self) -> f64 {
        match self.border.as_str() {
            "none" => 0.0,
            "double" => 5.0,
            _ => 2.0,
        }
    }

    pub fn size(&self) -> f64 {
        self.size_mm.as_f64().unwrap_or(45.0)
    }

    /// Identity of a position drawn with these options. Equal keys mean equal
    /// bytes, which is how a diagram used three times ships as one file.
    pub fn cache_key(&self, fen: &str) -> String {
        let mut payload = Map::from_iter([("fen".to_string(), Value::from(fen))]);
        if let Value::Object(options) = self.to_value() {
            payload.extend(options);
        }
        let dump = json::Dump { sort_keys: true, ..json::Dump::default() };
        short_hash(&dump.write(&Value::Object(payload)))
    }
}

/// The first sixteen digits of a SHA-1, which is how diagrams are named.
pub fn short_hash(text: &str) -> String {
    let mut digest = hash::sha1_hex(text.as_bytes());
    digest.truncate(16);
    digest
}

/// A rendered diagram, and what is needed to place it.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderResult {
    pub svg: String,
    pub fen: String,
    pub width_mm: json::Number,
    pub height_mm: f64,
    pub cache_key: String,
    pub alt_text: String,
}

impl RenderResult {
    pub fn to_value(&self) -> Value {
        json!({
            "svg": self.svg,
            "fen": self.fen,
            "width_mm": self.width_mm,
            "height_mm": self.height_mm,
            "cache_key": self.cache_key,
            "alt_text": self.alt_text,
            "byte_size": self.svg.len(),
        })
    }
}

/// The position to draw, and its canonical FEN. An illegal one is still drawn:
/// an editor has to show the position you are in the middle of fixing.
pub fn board_to_draw(fen: &str) -> Result<(Board, String)> {
    let report = fen::parse_fen(fen, None);
    let Some(normalized) = &report.normalized else {
        let errors: Vec<&str> = report.errors().map(|issue| issue.message.as_str()).collect();
        let detail = if errors.is_empty() { "unreadable FEN".into() } else { errors.join("; ") };
        return Err(crate::error::Error::value(detail));
    };
    let board = Board::from_fen_960(normalized, report.chess960)?;
    Ok((board, normalized.clone()))
}

/// Draws a position as a self-contained SVG document.
pub fn render_svg(fen: &str, options: &RenderOptions) -> Result<RenderResult> {
    let (board, normalized) = board_to_draw(fen)?;
    let title = short_description(&board, &options.caption);
    let description = describe_position(&board);
    let mut drawing = Drawing::new(options);
    drawing.open(&title, &description);
    drawing.definitions(&board)?;
    drawing.squares();
    drawing.marks();
    drawing.border();
    drawing.pieces(&board);
    drawing.arrows();
    drawing.coordinates();
    drawing.side_marker(&board);
    drawing.out.push_str("</svg>");
    Ok(RenderResult {
        height_mm: drawing.height_mm(),
        svg: drawing.out,
        cache_key: options.cache_key(&normalized),
        fen: normalized,
        width_mm: options.size_mm.clone(),
        alt_text: format!("{title}. {description}"),
    })
}

/// The document being written, and where the board sits inside its view box.
struct Drawing<'o> {
    options: &'o RenderOptions,
    flipped: bool,
    border: f64,
    origin: (f64, f64),
    width: f64,
    height: f64,
    out: String,
}

/// Appends formatted text. Writing to a `String` cannot fail.
macro_rules! put {
    ($drawing:expr, $($arg:tt)*) => {{
        let _ = write!($drawing.out, $($arg)*);
    }};
}

impl<'o> Drawing<'o> {
    fn new(options: &'o RenderOptions) -> Drawing<'o> {
        let border = options.border_width();
        let coordinates = if options.coordinates { COORD_MARGIN } else { 0.0 };
        let marker = if options.side_to_move == "marker" { MARKER_MARGIN } else { 0.0 };
        Drawing {
            options,
            flipped: options.orientation == "black",
            border,
            origin: (coordinates + border, border),
            width: coordinates + BOARD_SIZE + 2.0 * border + marker,
            height: BOARD_SIZE + 2.0 * border + coordinates,
            out: String::with_capacity(8192),
        }
    }

    fn height_mm(&self) -> f64 {
        pystr::round(self.options.size() * self.height / self.width, 3)
    }

    /// Top-left corner of a square, for a board seen from White's side or not.
    fn corner_of(&self, file: u8, rank: u8, flipped: bool) -> (f64, f64) {
        let (column, row) = if flipped { (7 - file, rank) } else { (file, 7 - rank) };
        (
            self.origin.0 + f64::from(column) * SQUARE_SIZE,
            self.origin.1 + f64::from(row) * SQUARE_SIZE,
        )
    }

    fn corner(&self, sq: Square) -> (f64, f64) {
        self.corner_of(file_of(sq), rank_of(sq), self.flipped)
    }

    fn centre(&self, sq: Square) -> (f64, f64) {
        let (x, y) = self.corner(sq);
        (x + SQUARE_SIZE / 2.0, y + SQUARE_SIZE / 2.0)
    }

    fn open(&mut self, title: &str, description: &str) {
        let title = xml_escape(title);
        let xlink = if self.options.compat_xlink {
            r#" xmlns:xlink="http://www.w3.org/1999/xlink""#
        } else {
            ""
        };
        // Stroke properties inherit, so they are declared once, here.
        put!(
            self,
            r#"<svg xmlns="http://www.w3.org/2000/svg"{xlink} version="1.1" viewBox="0 0 {} {}" width="{}mm" height="{}mm" stroke-width="1.2" stroke-linejoin="round" role="img" aria-label="{title}"><title>{title}</title><desc>{}</desc>"#,
            num(self.width),
            num(self.height),
            num(self.options.size()),
            num(self.height_mm()),
            xml_escape(description)
        );
    }

    /// Defines each piece of the position once, in an order that does not
    /// depend on where the pieces stand.
    fn definitions(&mut self, board: &Board) -> Result<()> {
        let mut needed: Vec<(char, bool)> = board
            .piece_map()
            .into_iter()
            .map(|(_, piece)| (piece.kind.letter().to_ascii_uppercase(), !piece.color.is_white()))
            .collect();
        if needed.is_empty() {
            return Ok(());
        }
        needed.sort_unstable();
        needed.dedup();
        let options = self.options;
        self.out.push_str("<defs>");
        for (letter, is_black) in needed {
            let (fill, detail) = if is_black {
                (&options.piece_dark, &options.piece_light)
            } else {
                (&options.piece_light, &options.outline)
            };
            // Colours go on the group: repeating them on every primitive would
            // cost half the size budget of a full board.
            let id = piece_id(letter, is_black);
            put!(self, r#"<g id="{id}" fill="{fill}" stroke="{}">"#, options.outline);
            for shape in piece_shapes(letter.encode_utf8(&mut [0; 4]))? {
                self.out.push_str(&shape_svg(shape, detail));
            }
            self.out.push_str("</g>");
        }
        self.out.push_str("</defs>");
        Ok(())
    }

    /// The light squares are one backdrop, and only the dark ones are drawn.
    fn squares(&mut self) {
        let (light, dark) = (&self.options.light, &self.options.dark);
        let side = num(BOARD_SIZE);
        let (x, y) = (num(self.origin.0), num(self.origin.1));
        put!(self, r#"<rect x="{x}" y="{y}" width="{side}" height="{side}" fill="{light}"/>"#);
        self.out.push_str(r#"<path d=""#);
        let step = num(SQUARE_SIZE);
        for rank in 0..8 {
            for file in (rank % 2..8).step_by(2) {
                let (x, y) = self.corner_of(file, rank, false);
                put!(self, "M{} {}h{step}v{step}h-{step}z", num(x), num(y));
            }
        }
        put!(self, r#"" fill="{dark}"/>"#);
    }

    /// The last move and the highlighted squares, under the pieces.
    fn marks(&mut self) {
        let options = self.options;
        let last = &options.last_move;
        if pystr::len(last) >= 4 {
            for range in [0..2, 2..4] {
                self.overlay(last.get(range).unwrap_or(""), DEFAULT_MARK_COLOUR, 0.4);
            }
        }
        for token in &options.highlights {
            let (colour, name) = split_colour(token);
            self.overlay(name, colour, 0.45);
        }
    }

    fn overlay(&mut self, name: &str, colour: &str, opacity: f64) {
        let Some(sq) = parse_square(name) else { return };
        let (x, y) = self.corner(sq);
        let side = num(SQUARE_SIZE);
        put!(
            self,
            r#"<rect x="{}" y="{}" width="{side}" height="{side}" fill="{colour}" opacity="{}"/>"#,
            num(x),
            num(y),
            num(opacity)
        );
    }

    fn border(&mut self) {
        if self.border <= 0.0 {
            return;
        }
        let colour = &self.options.border_colour;
        let half = self.border / 2.0;
        let side = num(BOARD_SIZE + self.border);
        put!(
            self,
            r#"<rect x="{}" y="{}" width="{side}" height="{side}" fill="none" stroke="{colour}" stroke-width="{}"/>"#,
            num(self.origin.0 - half),
            num(self.origin.1 - half),
            num(self.border)
        );
        if self.options.border == "double" {
            let inset = self.border * 1.6;
            let side = num(BOARD_SIZE - 2.0 * inset);
            put!(
                self,
                r#"<rect x="{}" y="{}" width="{side}" height="{side}" fill="none" stroke="{colour}" stroke-width="0.8"/>"#,
                num(self.origin.0 + inset),
                num(self.origin.1 + inset)
            );
        }
    }

    fn pieces(&mut self, board: &Board) {
        for sq in 0..64 {
            let Some(Piece { color, kind }) = board.piece_at(sq) else { continue };
            let (x, y) = self.corner(sq);
            let id = piece_id(kind.letter(), !color.is_white());
            put!(self, r##"<use href="#{id}""##);
            if self.options.compat_xlink {
                put!(self, r##" xlink:href="#{id}""##);
            }
            put!(self, r#" x="{}" y="{}"/>"#, num(x), num(y));
        }
    }

    /// `[%cal]` arrows, from the centre of one square to that of another.
    fn arrows(&mut self) {
        let options = self.options;
        for (index, token) in options.arrows.iter().enumerate() {
            let (colour, body) = split_colour(token);
            let ends = body.get(..2).zip(body.get(2..));
            let Some((Some(from), Some(to))) =
                ends.map(|(from, to)| (parse_square(from), parse_square(to)))
            else {
                continue;
            };
            let ((x1, y1), (x2, y2)) = (self.centre(from), self.centre(to));
            put!(
                self,
                r#"<marker id="ah{index}" markerWidth="4" markerHeight="4" refX="2.6" refY="2" orient="auto"><path d="M0 0L4 2L0 4z" fill="{colour}"/></marker>"#
            );
            put!(
                self,
                r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{colour}" stroke-width="5" stroke-linecap="round" opacity="0.75" marker-end="url(#ah{index})"/>"##,
                num(x1),
                num(y1),
                num(x2),
                num(y2)
            );
        }
    }

    fn coordinates(&mut self) {
        if !self.options.coordinates {
            return;
        }
        for rank in 0..8 {
            let (_, y) = self.corner(square(0, rank));
            let at = (self.origin.0 - 5.0, y + SQUARE_SIZE / 2.0 + 4.0);
            self.label(at, "end", char::from(b'1' + rank));
        }
        for file in 0..8 {
            let (x, _) = self.corner(square(file, 0));
            let y = self.origin.1 + BOARD_SIZE + self.border + 12.0;
            self.label((x + SQUARE_SIZE / 2.0, y), "middle", char::from(b'a' + file));
        }
    }

    fn label(&mut self, (x, y): (f64, f64), anchor: &str, label: char) {
        put!(
            self,
            r#"<text x="{}" y="{}" font-size="11" fill="{}" text-anchor="{anchor}" font-family="serif">{label}</text>"#,
            num(x),
            num(y),
            self.options.border_colour
        );
    }

    /// The small square that says whose move it is: filled for Black, hollow
    /// for White, as printed chess books have it.
    fn side_marker(&mut self, board: &Board) {
        if self.options.side_to_move != "marker" {
            return;
        }
        let size = 8.0;
        let outline = &self.options.outline;
        let fill = if board.turn.is_white() { "none" } else { outline };
        put!(
            self,
            r#"<rect x="{}" y="{}" width="8" height="8" fill="{fill}" stroke="{outline}" stroke-width="1.2"/>"#,
            num(self.origin.0 + BOARD_SIZE + self.border + 2.0),
            num(self.origin.1 + BOARD_SIZE - size)
        );
    }
}

/// One primitive. It takes its colour from its group unless it is a detail.
pub fn shape_svg(shape: &Shape, detail: &str) -> String {
    let style =
        if shape.is_detail { format!(r#" fill="{detail}" stroke="none""#) } else { String::new() };
    match shape.outline {
        Outline::Polygon(points) => {
            let points: Vec<String> =
                points.iter().map(|&(x, y)| format!("{},{}", num(x), num(y))).collect();
            format!(r#"<polygon points="{}"{style}/>"#, points.join(" "))
        }
        Outline::Ellipse { cx, cy, rx, ry } if rx == ry => {
            format!(r#"<circle cx="{}" cy="{}" r="{}"{style}/>"#, num(cx), num(cy), num(rx))
        }
        Outline::Ellipse { cx, cy, rx, ry } => format!(
            r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}"{style}/>"#,
            num(cx),
            num(cy),
            num(rx),
            num(ry)
        ),
    }
}

/// The position in words. This is the only access a reader who cannot see the
/// diagram has to it.
pub fn describe_position(board: &Board) -> String {
    let side = |color: Color| {
        let mut listed = Vec::new();
        for kind in [
            PieceType::King,
            PieceType::Queen,
            PieceType::Rook,
            PieceType::Bishop,
            PieceType::Knight,
            PieceType::Pawn,
        ] {
            let prefix = match kind {
                PieceType::Pawn => String::new(),
                _ => kind.letter().to_ascii_uppercase().to_string(),
            };
            let squares: Vec<String> = (0..64)
                .filter(|&sq| board.piece_at(sq) == Some(Piece { color, kind }))
                .map(|sq| prefix.clone() + &square_name(sq))
                .collect();
            if !squares.is_empty() {
                listed.push(squares.join(", "));
            }
        }
        if listed.is_empty() { "no pieces".into() } else { listed.join("; ") }
    };
    format!("White: {}. Black: {}.", side(Color::White), side(Color::Black))
}

/// The caption, or who is to move.
pub fn short_description(board: &Board, caption: &str) -> String {
    if !caption.is_empty() {
        return caption.into();
    }
    let mover = if board.turn.is_white() { "White" } else { "Black" };
    format!("Chess diagram, {mover} to move")
}

fn piece_id(letter: char, is_black: bool) -> String {
    format!("{}{}", if is_black { 'b' } else { 'w' }, letter.to_ascii_lowercase())
}

/// `Ge2e4` is green and `e2e4`; a bare `e2e4` gets the default colour.
fn split_colour(token: &str) -> (&'static str, &str) {
    ARROW_COLOURS
        .iter()
        .find_map(|&(letter, colour)| Some((colour, token.strip_prefix(letter)?)))
        .unwrap_or((DEFAULT_MARK_COLOUR, token))
}

/// A number with two decimals at most, and no more of them than it needs.
pub fn num(value: f64) -> String {
    let text = format!("{value:.2}");
    match text.trim_end_matches('0').trim_end_matches('.') {
        "-0" => "0".into(),
        trimmed => trimmed.into(),
    }
}
