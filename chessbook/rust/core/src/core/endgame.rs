//! Endgame classification by material: `R+P vs R`, `B vs N`.
//!
//! Speelman's definition decides where an ending starts: each side has 13
//! points or less besides pawns. The stronger side is named first, as every
//! endgame manual writes it; when material is level, White is.

use super::game::Game;
use crate::json::{Get, Value, json};

/// At or below this in non-pawn material, per side.
pub const ENDGAME_POINTS: i64 = 13;

/// Families in the order an index presents them, simplest ending first.
pub const FAMILY_NAMES: [(&str, &str); 12] = [
    ("pawn", "Pawn endings"),
    ("knight", "Knight endings"),
    ("bishop", "Bishop endings"),
    ("bishop-knight", "Bishop against knight"),
    ("minor", "Minor piece endings"),
    ("rook", "Rook endings"),
    ("rook-minor", "Rook and minor piece"),
    ("queen", "Queen endings"),
    ("queen-minor", "Queen and minor piece"),
    ("queen-rook", "Queen and rook"),
    ("mixed", "Mixed material"),
    ("bare", "Bare king"),
];

/// What one side has on the board, its king excluded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Material {
    pub queens: i64,
    pub rooks: i64,
    pub bishops: i64,
    pub knights: i64,
    pub pawns: i64,
}

impl Material {
    /// Non-pawn material, which the threshold tests.
    pub fn points(&self) -> i64 {
        self.queens * 9 + self.rooks * 5 + (self.bishops + self.knights) * 3
    }

    pub fn total_points(&self) -> i64 {
        self.points() + self.pawns
    }

    /// Pieces other than king and pawns.
    pub fn piece_count(&self) -> i64 {
        self.queens + self.rooks + self.bishops + self.knights
    }

    pub fn is_bare_king(&self) -> bool {
        self.piece_count() == 0 && self.pawns == 0
    }

    /// `2R+3P`, or `K` for a side with nothing else.
    pub fn code(&self) -> String {
        let parts: Vec<String> = [
            (self.queens, 'Q'),
            (self.rooks, 'R'),
            (self.bishops, 'B'),
            (self.knights, 'N'),
            (self.pawns, 'P'),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, letter)| if count > 1 { format!("{count}{letter}") } else { letter.into() })
        .collect();
        if parts.is_empty() { "K".into() } else { parts.join("+") }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "queens": self.queens,
            "rooks": self.rooks,
            "bishops": self.bishops,
            "knights": self.knights,
            "pawns": self.pawns,
        })
    }

    pub fn from_value(data: &Value) -> Material {
        Material {
            queens: data.integer("queens", 0),
            rooks: data.integer("rooks", 0),
            bishops: data.integer("bishops", 0),
            knights: data.integer("knights", 0),
            pawns: data.integer("pawns", 0),
        }
    }
}

/// The ending a game reached, if it reached one.
#[derive(Clone, Debug, PartialEq)]
pub struct EndgameResult {
    pub reached: bool,
    pub code: String,
    pub family: String,
    pub ply: i64,
    pub fen: String,
    pub white: Material,
    pub black: Material,
    /// `white`, `black` or `equal`: the side the code names first.
    pub stronger: String,
    pub opposite_bishops: bool,
}

impl Default for EndgameResult {
    fn default() -> Self {
        EndgameResult {
            reached: false,
            code: String::new(),
            family: String::new(),
            ply: 0,
            fen: String::new(),
            white: Material::default(),
            black: Material::default(),
            stronger: "equal".into(),
            opposite_bishops: false,
        }
    }
}

impl EndgameResult {
    /// The move number a book prints for where the ending began.
    pub fn move_number(&self) -> i64 {
        (self.ply + 1).div_euclid(2)
    }

    pub fn to_value(&self) -> Value {
        json!({
            "reached": self.reached,
            "code": self.code,
            "family": self.family,
            "ply": self.ply,
            "fen": self.fen,
            "white": self.white.to_value(),
            "black": self.black.to_value(),
            "stronger": self.stronger,
            "opposite_bishops": self.opposite_bishops,
        })
    }

    pub fn from_value(data: &Value) -> EndgameResult {
        EndgameResult {
            reached: data.flag("reached"),
            code: data.text("code"),
            family: data.text("family"),
            ply: data.integer("ply", 0),
            fen: data.text("fen"),
            white: Material::from_value(data.field("white")),
            black: Material::from_value(data.field("black")),
            stronger: data.text_or("stronger", "equal"),
            opposite_bishops: data.flag("opposite_bishops"),
        }
    }
}

fn placement(fen: &str) -> &str {
    fen.split(' ').next().unwrap_or("")
}

/// Both sides' material, White's first, from the FEN's piece field.
pub fn material_from_fen(fen: &str) -> (Material, Material) {
    let count = |letter: char| placement(fen).chars().filter(|&c| c == letter).count() as i64;
    let side = |[queens, rooks, bishops, knights, pawns]: [char; 5]| Material {
        queens: count(queens),
        rooks: count(rooks),
        bishops: count(bishops),
        knights: count(knights),
        pawns: count(pawns),
    };
    (side(['Q', 'R', 'B', 'N', 'P']), side(['q', 'r', 'b', 'n', 'p']))
}

/// The first endgame position of the main line. `reached` is false for a game
/// that never simplified.
pub fn classify_endgame(game: &Game) -> EndgameResult {
    let start = game.start_fen.iter().map(|fen| (0, fen));
    start
        .chain(game.moves.iter().map(|mv| (mv.ply, &mv.fen_after)))
        .filter(|(_, fen)| !fen.is_empty())
        .find_map(|(ply, fen)| {
            let (white, black) = material_from_fen(fen);
            (white.points() <= ENDGAME_POINTS && black.points() <= ENDGAME_POINTS)
                .then(|| describe(fen, ply, white, black))
        })
        .unwrap_or_default()
}

fn describe(fen: &str, ply: i64, white: Material, black: Material) -> EndgameResult {
    let (stronger, first, second) = match white.total_points().cmp(&black.total_points()) {
        std::cmp::Ordering::Less => ("black", black, white),
        std::cmp::Ordering::Equal => ("equal", white, black),
        std::cmp::Ordering::Greater => ("white", white, black),
    };
    EndgameResult {
        reached: true,
        code: format!("{} vs {}", first.code(), second.code()),
        family: family(&white, &black).into(),
        ply,
        fen: fen.into(),
        white,
        black,
        stronger: stronger.into(),
        opposite_bishops: opposite_bishops(fen, &white, &black),
    }
}

/// Groups the ending the way an endgame book chapters them.
fn family(white: &Material, black: &Material) -> &'static str {
    if white.is_bare_king() || black.is_bare_king() {
        // Basic mates belong together, whatever piece gives them.
        return if white.piece_count() + black.piece_count() == 0 { "pawn" } else { "bare" };
    }
    let bishops = white.bishops + black.bishops;
    let knights = white.knights + black.knights;
    let queens = white.queens + black.queens > 0;
    let rooks = white.rooks + black.rooks > 0;
    match (queens, rooks, bishops + knights > 0) {
        (true, true, true) => "mixed",
        (true, true, false) => "queen-rook",
        (true, false, true) => "queen-minor",
        (true, false, false) => "queen",
        (false, true, true) => "rook-minor",
        (false, true, false) => "rook",
        (false, false, false) => "pawn",
        (false, false, true) => match (bishops, knights) {
            (1.., 1..) if white.piece_count() == 1 && black.piece_count() == 1 => "bishop-knight",
            (1..=2, 0) => "bishop",
            (0, 1..=2) => "knight",
            _ => "minor",
        },
    }
}

/// Exactly one bishop each, on unlike colours.
fn opposite_bishops(fen: &str, white: &Material, black: &Material) -> bool {
    if white.bishops != 1 || black.bishops != 1 {
        return false;
    }
    let mut shades = [None; 2];
    for (rank, row) in placement(fen).split('/').enumerate() {
        let mut file = 0;
        for c in row.chars() {
            match c {
                'B' => shades[0] = Some((rank + file) % 2),
                'b' => shades[1] = Some((rank + file) % 2),
                _ => {}
            }
            file += c.to_digit(10).unwrap_or(1) as usize;
        }
    }
    shades[0] != shades[1]
}
