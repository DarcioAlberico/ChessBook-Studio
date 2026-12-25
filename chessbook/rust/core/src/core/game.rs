//! The game model.
//!
//! Everything downstream -- layout, the move list, the validator -- reads this
//! model rather than PGN text. It is a plain tree: no chess logic, no
//! rendering, no I/O.
//!
//! Moves are stored in English SAN; the notation language is a presentation
//! choice. Every move carries `fen_after`, so a book can be read back without
//! replaying anything. A variation hangs off the move it replaces: its first
//! move is an alternative to *that* move, not to the one after.

use indexmap::IndexMap;

use crate::json::{Get, Map, Value, json};

/// The tags PGN requires, in the order they must be written.
pub const SEVEN_TAG_ROSTER: [&str; 7] =
    ["Event", "Site", "Date", "Round", "White", "Black", "Result"];

pub type Texts = IndexMap<String, String>;

pub fn texts_from(entries: &Map<String, Value>) -> Texts {
    entries.iter().map(|(key, value)| (key.clone(), crate::json::text_of(value))).collect()
}

fn texts_to(entries: &Texts) -> Value {
    entries.iter().map(|(key, value)| (key.clone(), Value::from(value.as_str()))).collect()
}

/// Where a game came from, so a problem can be traced back to its line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceRef {
    pub path: String,
    pub game_index: i64,
    pub line_number: i64,
}

impl SourceRef {
    pub fn to_value(&self) -> Value {
        json!({
            "path": self.path,
            "game_index": self.game_index,
            "line_number": self.line_number,
        })
    }

    pub fn from_value(data: &Value) -> SourceRef {
        SourceRef {
            path: data.text("path"),
            game_index: data.integer("game_index", 0),
            line_number: data.integer("line_number", 0),
        }
    }
}

/// A request to typeset a diagram at this point in the game.
///
/// `origin` says who asked, which decides what a rebuild does: `pgn` came from
/// a `{[#]}` marker and is regenerated, `manual` was placed by the author and
/// must survive, `auto` came from a spacing rule and may be moved.
#[derive(Clone, Debug, PartialEq)]
pub struct DiagramRequest {
    pub origin: String,
    pub caption: String,
    pub orientation: String,
    pub options: Map<String, Value>,
}

impl DiagramRequest {
    pub fn new(origin: &str) -> DiagramRequest {
        DiagramRequest {
            origin: origin.into(),
            caption: String::new(),
            orientation: String::new(),
            options: Map::new(),
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "origin": self.origin,
            "caption": self.caption,
            "orientation": self.orientation,
            "options": self.options,
        })
    }

    pub fn from_value(data: &Value) -> DiagramRequest {
        DiagramRequest {
            origin: data.text_or("origin", "pgn"),
            caption: data.text("caption"),
            orientation: data.text("orientation"),
            options: data.entries("options"),
        }
    }
}

/// The `[%...]` markers ChessBase, Lichess and Chess.com write in comments.
///
/// They are lifted out so the visible prose stays clean, and kept so an export
/// can put them back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoveAnnotations {
    pub emt: String,
    pub clock: String,
    pub evaluation: String,
    pub arrows: Vec<String>,
    pub highlights: Vec<String>,
    pub extra: Texts,
}

impl MoveAnnotations {
    pub fn is_empty(&self) -> bool {
        *self == MoveAnnotations::default()
    }

    pub fn to_value(&self) -> Value {
        json!({
            "emt": self.emt,
            "clock": self.clock,
            "evaluation": self.evaluation,
            "arrows": self.arrows,
            "highlights": self.highlights,
            "extra": texts_to(&self.extra),
        })
    }

    pub fn from_value(data: &Value) -> MoveAnnotations {
        MoveAnnotations {
            emt: data.text("emt"),
            clock: data.text("clock"),
            evaluation: data.text("evaluation"),
            arrows: data.texts("arrows"),
            highlights: data.texts("highlights"),
            extra: texts_from(&data.entries("extra")),
        }
    }
}

/// One move, plus everything a book prints around it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Move {
    pub san: String,
    pub uci: String,
    pub fen_after: String,
    pub ply: i64,
    pub nags: Vec<i64>,
    pub comment_before: String,
    pub comment_after: String,
    pub variations: Vec<Vec<Move>>,
    pub diagram: Option<DiagramRequest>,
    pub annotations: MoveAnnotations,
    /// As `diagram` and `annotations`, for `comment_before`, which the opening
    /// move of a variation carries: a `{[#]}` there asks for the position
    /// *before* it.
    pub diagram_before: bool,
    pub annotations_before: MoveAnnotations,
}

impl Move {
    /// The number a book prints: ply 1 and 2 are both move 1.
    pub fn move_number(&self) -> i64 {
        (self.ply + 1).div_euclid(2)
    }

    pub fn is_white(&self) -> bool {
        self.ply.rem_euclid(2) == 1
    }

    /// `12.` for White; `12...` for Black, only when `force` says something
    /// interrupted the flow.
    pub fn number_prefix(&self, force: bool) -> String {
        match (self.is_white(), force) {
            (true, _) => format!("{}.", self.move_number()),
            (false, true) => format!("{}...", self.move_number()),
            (false, false) => String::new(),
        }
    }

    /// Empty fields are left out, so serialized games stay small and diff well.
    pub fn to_value(&self) -> Value {
        let mut data = json!({
            "san": self.san,
            "uci": self.uci,
            "fen_after": self.fen_after,
            "ply": self.ply,
        });
        if !self.nags.is_empty() {
            data["nags"] = json!(self.nags);
        }
        if !self.comment_before.is_empty() {
            data["comment_before"] = json!(self.comment_before);
        }
        if !self.comment_after.is_empty() {
            data["comment_after"] = json!(self.comment_after);
        }
        if !self.variations.is_empty() {
            data["variations"] = self.variations.iter().map(|line| line_to_value(line)).collect();
        }
        if let Some(diagram) = &self.diagram {
            data["diagram"] = diagram.to_value();
        }
        if !self.annotations.is_empty() {
            data["annotations"] = self.annotations.to_value();
        }
        if self.diagram_before {
            data["diagram_before"] = json!(true);
        }
        if !self.annotations_before.is_empty() {
            data["annotations_before"] = self.annotations_before.to_value();
        }
        data
    }

    pub fn from_value(data: &Value) -> Move {
        Move {
            san: data.text("san"),
            uci: data.text("uci"),
            fen_after: data.text("fen_after"),
            ply: data.integer("ply", 0),
            nags: data.integers("nags"),
            comment_before: data.text("comment_before"),
            comment_after: data.text("comment_after"),
            variations: data.list("variations").iter().map(line_from_value).collect(),
            diagram: match data.field("diagram") {
                Value::Null => None,
                diagram => Some(DiagramRequest::from_value(diagram)),
            },
            annotations: MoveAnnotations::from_value(data.field("annotations")),
            diagram_before: data.flag("diagram_before"),
            annotations_before: MoveAnnotations::from_value(data.field("annotations_before")),
        }
    }
}

pub fn line_to_value(line: &[Move]) -> Value {
    line.iter().map(Move::to_value).collect()
}

pub fn line_from_value(line: &Value) -> Vec<Move> {
    line.as_array().map_or_else(Vec::new, |moves| moves.iter().map(Move::from_value).collect())
}

/// One game: headers, moves, and where it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub headers: Texts,
    pub moves: Vec<Move>,
    pub start_fen: Option<String>,
    pub result: String,
    pub eco: Option<String>,
    pub opening_name: Option<String>,
    pub source: SourceRef,
    pub comment_before: String,
    pub comment_after: String,
    /// The author asked for a diagram before the first move, which is how a
    /// book that starts from a position says "print this".
    pub start_diagram: bool,
    /// Markers from the opening comment, `comment_before`.
    pub annotations: MoveAnnotations,
}

impl Default for Game {
    fn default() -> Game {
        Game {
            headers: Texts::new(),
            moves: Vec::new(),
            start_fen: None,
            result: "*".into(),
            eco: None,
            opening_name: None,
            source: SourceRef::default(),
            comment_before: String::new(),
            comment_after: String::new(),
            start_diagram: false,
            annotations: MoveAnnotations::default(),
        }
    }
}

impl Game {
    /// A header's value, or an empty string.
    pub fn header(&self, tag: &str) -> &str {
        self.headers.get(tag).map_or("", String::as_str)
    }

    /// The rating, or an empty string for the placeholders PGN uses.
    pub fn elo(&self, white: bool) -> &str {
        let raw = self.header(if white { "WhiteElo" } else { "BlackElo" });
        match crate::pystr::strip(raw) {
            "?" | "-" | "0" => "",
            rating => rating,
        }
    }

    /// Every move with its variation depth, in reading order: a move, then its
    /// variations, then the move after it.
    pub fn walk(&self) -> Vec<(&Move, usize)> {
        fn visit<'a>(line: &'a [Move], depth: usize, out: &mut Vec<(&'a Move, usize)>) {
            for mv in line {
                out.push((mv, depth));
                for variation in &mv.variations {
                    visit(variation, depth + 1, out);
                }
            }
        }
        let mut moves = Vec::new();
        visit(&self.moves, 0, &mut moves);
        moves
    }

    pub fn to_value(&self) -> Value {
        let mut data = json!({
            "headers": texts_to(&self.headers),
            "moves": line_to_value(&self.moves),
            "result": self.result,
            "source": self.source.to_value(),
        });
        for (key, value) in [
            ("start_fen", &self.start_fen),
            ("eco", &self.eco),
            ("opening_name", &self.opening_name),
        ] {
            if let Some(text) = value.as_ref().filter(|text| !text.is_empty()) {
                data[key] = json!(text);
            }
        }
        if !self.comment_before.is_empty() {
            data["comment_before"] = json!(self.comment_before);
        }
        if !self.comment_after.is_empty() {
            data["comment_after"] = json!(self.comment_after);
        }
        if self.start_diagram {
            data["start_diagram"] = json!(true);
        }
        if !self.annotations.is_empty() {
            data["annotations"] = self.annotations.to_value();
        }
        data
    }

    pub fn from_value(data: &Value) -> Game {
        let optional = |key: &str| match data.field(key) {
            Value::Null => None,
            other => Some(crate::json::text_of(other)),
        };
        Game {
            headers: texts_from(&data.entries("headers")),
            moves: line_from_value(data.field("moves")),
            start_fen: optional("start_fen"),
            result: data.text_or("result", "*"),
            eco: optional("eco"),
            opening_name: optional("opening_name"),
            source: SourceRef::from_value(data.field("source")),
            comment_before: data.text("comment_before"),
            comment_after: data.text("comment_after"),
            start_diagram: data.flag("start_diagram"),
            annotations: MoveAnnotations::from_value(data.field("annotations")),
        }
    }
}
