//! Opening classification.
//!
//! Codes come from the position, not the move order: a game is replayed and
//! keeps the deepest entry any position matched. A Najdorf reached through a
//! Scheveningen move order is a Najdorf, which is what a reader looking it up
//! expects.

use std::collections::HashMap;
use std::sync::LazyLock;

pub use super::eco_table::ECO_LINES;
use super::game::Game;
use crate::board::Board;
use crate::json::{Value, json};
use crate::pystr;

/// How far past the deepest entry a game is replayed before giving up. A
/// transposition can happen a few moves after a line ends, not twenty.
const TRANSPOSITION_MARGIN: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EcoResult {
    pub code: String,
    pub name: String,
    pub ply: usize,
    /// The code came from the game's own tag rather than the position.
    pub from_header: bool,
}

impl EcoResult {
    pub fn is_known(&self) -> bool {
        !self.code.is_empty()
    }

    pub fn to_value(&self) -> Value {
        json!({
            "code": self.code,
            "name": self.name,
            "ply": self.ply,
            "from_header": self.from_header,
        })
    }
}

struct Index {
    /// EPD to code, name and ply.
    entries: HashMap<String, (&'static str, &'static str, usize)>,
    search_depth: usize,
}

static INDEX: LazyLock<Index> = LazyLock::new(|| {
    let mut entries: HashMap<String, (&str, &str, usize)> = HashMap::new();
    for (code, name, line) in ECO_LINES {
        let mut board = Board::starting();
        let mut ply = 0;
        for san in line.split(' ') {
            board.push_san(san).unwrap_or_else(|error| panic!("{code}: {error}"));
            ply += 1;
        }
        // A deeper line wins if two reach the same position.
        let entry = entries.entry(board.epd()).or_insert((code, name, ply));
        if ply > entry.2 {
            *entry = (code, name, ply);
        }
    }
    let deepest = entries.values().map(|entry| entry.2).max().unwrap_or(0);
    Index { entries, search_depth: deepest + TRANSPOSITION_MARGIN }
});

/// Classifies a single position, if it is in the table.
pub fn lookup_position(board: &Board) -> Option<EcoResult> {
    let &(code, name, ply) = INDEX.entries.get(&board.epd())?;
    Some(EcoResult { code: code.into(), name: name.into(), ply, from_header: false })
}

/// Classifies a sequence of English SAN moves. A move that cannot be played
/// ends the walk, so a game that goes wrong later still gets its opening.
pub fn classify_moves<'a>(moves: impl IntoIterator<Item = &'a str>) -> EcoResult {
    let mut board = Board::starting();
    let mut best = EcoResult::default();
    for san in moves.into_iter().take(INDEX.search_depth) {
        if board.push_san(san).is_err() {
            break;
        }
        if let Some(found) = lookup_position(&board).filter(|found| found.ply >= best.ply) {
            best = found;
        }
    }
    best
}

/// Classifies a game, by its own ECO tag when `prefer_header` allows and the
/// tag holds a real code. A game from a set-up position has no opening.
pub fn classify_game(game: &Game, prefer_header: bool) -> EcoResult {
    if game.start_fen.is_some() {
        return EcoResult::default();
    }
    if let Some(eco) = game.eco.as_deref().filter(|_| prefer_header) {
        let code = pystr::strip(eco).to_uppercase();
        if starts_with_code(&code) {
            let name = game.opening_name.clone().filter(|name| !name.is_empty());
            return EcoResult {
                name: name.unwrap_or_else(|| name_for_code(&code).into()),
                code,
                ply: 0,
                from_header: true,
            };
        }
    }
    classify_moves(game.moves.iter().map(|mv| mv.san.as_str()))
}

fn starts_with_code(text: &str) -> bool {
    let mut chars = text.chars();
    matches!(chars.next(), Some('A'..='E'))
        && matches!((chars.next(), chars.next()), (Some(a), Some(b)) if pystr::is_decimal(a) && pystr::is_decimal(b))
}

/// The volume name for an ECO letter, for index headings.
pub fn eco_letter_name(letter: &str) -> &'static str {
    match letter {
        "A" | "a" => "Flank openings",
        "B" | "b" => "Semi-open games",
        "C" | "c" => "Open games and the French",
        "D" | "d" => "Closed and semi-closed games",
        "E" | "e" => "Indian defences",
        _ => "",
    }
}

pub fn name_for_code(code: &str) -> &'static str {
    ECO_LINES.iter().find(|line| line.0 == code).map_or("", |line| line.1)
}
