//! Themes: what a game is *about*.
//!
//! The author's own marking comes first: a `Theme` tag, a `{[%theme pin]}`
//! marker, or the NAG already written. On top of it, themes the position
//! proves: mate, a discovered check, an underpromotion. Nothing that needs
//! evaluation is derived -- telling a sacrifice from a blunder takes an engine
//! or an annotator.

use indexmap::IndexMap;
use unicode_normalization::UnicodeNormalization;

use super::endgame::classify_endgame;
use super::game::{Game, Move, MoveAnnotations};
use crate::board::{
    Board, PieceType, STARTING_FEN, Square, file_of, king_attacks, parse_square, rank_of,
    scan_forward, square,
};
use crate::json::{Get, Value, json};
use crate::pystr;

/// PGN tags read as a comma or semicolon separated list of themes.
pub const THEME_TAGS: [&str; 3] = ["Theme", "Themes", "ChessBookThemes"];

/// A decisive game of this many moves or fewer is a miniature.
pub const MINIATURE_MOVES: usize = 25;

const TACTICAL: &str = "tactical";
const STRATEGIC: &str = "strategic";
const ENDGAME: &str = "endgame";
const FORM: &str = "form";

/// Identifier, display name, category. Any other theme is kept as written.
pub const THEMES: [(&str, &str, &str); 37] = [
    ("checkmate", "Checkmate", TACTICAL),
    ("back-rank-mate", "Back rank mate", TACTICAL),
    ("smothered-mate", "Smothered mate", TACTICAL),
    ("stalemate", "Stalemate", TACTICAL),
    ("discovered-check", "Discovered check", TACTICAL),
    ("double-check", "Double check", TACTICAL),
    ("sacrifice", "Sacrifice", TACTICAL),
    ("compensation", "Compensation for material", TACTICAL),
    ("attack", "Attack on the king", TACTICAL),
    ("counterplay", "Counterplay", TACTICAL),
    ("initiative", "Initiative", TACTICAL),
    ("pin", "Pin", TACTICAL),
    ("fork", "Fork", TACTICAL),
    ("skewer", "Skewer", TACTICAL),
    ("deflection", "Deflection", TACTICAL),
    ("decoy", "Decoy", TACTICAL),
    ("zwischenzug", "Zwischenzug", TACTICAL),
    ("perpetual-check", "Perpetual check", TACTICAL),
    ("zugzwang", "Zugzwang", STRATEGIC),
    ("space", "Space advantage", STRATEGIC),
    ("development", "Lead in development", STRATEGIC),
    ("weak-pawns", "Weak pawn structure", STRATEGIC),
    ("weak-king", "Exposed king", STRATEGIC),
    ("back-rank-weakness", "Weak back rank", STRATEGIC),
    ("opposite-castling", "Castling on opposite wings", STRATEGIC),
    ("passed-pawn", "Passed pawn", STRATEGIC),
    ("isolated-pawn", "Isolated pawn", STRATEGIC),
    ("outpost", "Outpost", STRATEGIC),
    ("bishop-pair", "Bishop pair", STRATEGIC),
    ("novelty", "Opening novelty", STRATEGIC),
    ("promotion", "Promotion", ENDGAME),
    ("underpromotion", "Underpromotion", ENDGAME),
    ("opposite-bishops", "Opposite-coloured bishops", ENDGAME),
    ("endgame-technique", "Endgame technique", ENDGAME),
    ("miniature", "Miniature", FORM),
    ("en-passant", "En passant", FORM),
    ("time-trouble", "Time trouble", FORM),
];

/// NAGs that name a theme. The graded advantages are left out: "White is
/// slightly better" is true of every position ever reached.
fn nag_theme(code: i64) -> Option<&'static str> {
    Some(match code {
        22 | 23 => "zugzwang",
        26..=29 => "space",
        32..=35 => "development",
        36..=39 => "initiative",
        40 | 41 => "attack",
        44..=47 => "compensation",
        66 | 67 => "back-rank-weakness",
        70 | 71 | 74 | 75 => "weak-king",
        78..=81 => "weak-pawns",
        132..=135 => "counterplay",
        136..=139 => "time-trouble",
        146 => "novelty",
        _ => return None,
    })
}

/// Who says the theme is there, the most trusted first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Origin {
    Manual,
    Nag,
    Derived,
}

impl Origin {
    pub fn name(self) -> &'static str {
        match self {
            Origin::Manual => "manual",
            Origin::Nag => "nag",
            Origin::Derived => "derived",
        }
    }
}

/// One theme found in one game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeTag {
    pub theme: String,
    pub origin: Origin,
    /// 0 for a theme of the whole game.
    pub ply: i64,
}

impl ThemeTag {
    pub fn name(&self) -> String {
        theme_name(&self.theme)
    }

    pub fn to_value(&self) -> Value {
        json!({"theme": self.theme, "origin": self.origin.name(), "ply": self.ply})
    }

    pub fn from_value(data: &Value) -> ThemeTag {
        ThemeTag {
            theme: data.text("theme"),
            origin: match data.text("origin").as_str() {
                "nag" => Origin::Nag,
                "derived" => Origin::Derived,
                _ => Origin::Manual,
            },
            ply: data.integer("ply", 0),
        }
    }
}

/// The display name of a theme, catalogued or not.
pub fn theme_name(identifier: &str) -> String {
    if let Some(entry) = THEMES.iter().find(|entry| entry.0 == identifier) {
        return entry.1.into();
    }
    let words = identifier.replace(['-', '_'], " ");
    let mut chars = pystr::strip(&words).chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// Folds an author's spelling onto a catalogue identifier. `Back Rank Mate` and
/// `back_rank_mate` are one theme; an unknown one keeps its own slug.
pub fn normalize(raw: &str) -> String {
    let text: String = raw.nfc().collect();
    let mut slug = String::new();
    let mut in_gap = false;
    for c in pystr::strip(&text).to_lowercase().chars() {
        let gap = pystr::is_space(c) || c == '_';
        if gap && !in_gap {
            slug.push('-');
        } else if c == '-' || pystr::is_alnum(c) {
            slug.push(c);
        }
        in_gap = gap;
    }
    let slug = slug.trim_matches('-');
    match slug {
        "mate" | "mate-in-one" => "checkmate",
        "back-rank" => "back-rank-mate",
        "smothered" => "smothered-mate",
        "sac" | "queen-sacrifice" | "exchange-sacrifice" => "sacrifice",
        "discovered-attack" => "discovered-check",
        "opposite-coloured-bishops" | "opposite-color-bishops" => "opposite-bishops",
        "opposite-side-castling" => "opposite-castling",
        "ep" => "en-passant",
        "zeitnot" => "time-trouble",
        other => other,
    }
    .into()
}

/// Every theme of a game, once each, sorted. Without `derive`, only what a
/// human marked.
pub fn collect_themes(game: &Game, derive: bool) -> Vec<ThemeTag> {
    let mut found: IndexMap<String, ThemeTag> = IndexMap::new();
    let mut record = |theme: String, origin: Origin, ply: i64| {
        // The author outranks a NAG, which outranks a derivation.
        let known = found.get(&theme).is_some_and(|tag| tag.origin <= origin);
        if !theme.is_empty() && !known {
            found.insert(theme.clone(), ThemeTag { theme, origin, ply });
        }
    };

    for raw in THEME_TAGS.iter().flat_map(|tag| split_list(game.header(tag))) {
        record(normalize(raw), Origin::Manual, 0);
    }
    for raw in marked_themes(&game.annotations) {
        record(normalize(raw), Origin::Manual, 0);
    }
    for (mv, _) in game.walk() {
        for raw in marked_themes(&mv.annotations_before).chain(marked_themes(&mv.annotations)) {
            record(normalize(raw), Origin::Manual, mv.ply);
        }
        for theme in mv.nags.iter().filter_map(|&code| nag_theme(code)) {
            record(theme.into(), Origin::Nag, mv.ply);
        }
    }
    if derive {
        for (theme, ply) in derived_themes(game) {
            record(theme.into(), Origin::Derived, ply);
        }
    }
    let mut tags: Vec<ThemeTag> = found.into_values().collect();
    tags.sort_by(|a, b| a.theme.cmp(&b.theme));
    tags
}

fn split_list(value: &str) -> impl Iterator<Item = &str> {
    value.split([',', ';']).map(pystr::strip).filter(|part| !part.is_empty())
}

fn marked_themes(annotations: &MoveAnnotations) -> impl Iterator<Item = &str> {
    ["theme", "themes"]
        .into_iter()
        .filter_map(|opcode| annotations.extra.get(opcode))
        .flat_map(|value| split_list(value))
}

type Found = Vec<(&'static str, i64)>;

fn derived_themes(game: &Game) -> Found {
    let mut found = Found::new();
    let Some(last) = game.moves.last() else { return found };

    for (index, mv) in game.moves.iter().enumerate() {
        if let Some((_, piece)) = mv.san.split_once('=') {
            let queen = matches!(piece.chars().next(), Some(c) if !"RBNrbn".contains(c));
            found.push((if queen { "promotion" } else { "underpromotion" }, mv.ply));
        }
        if is_en_passant(game, index) {
            found.push(("en-passant", mv.ply));
        }
        let Some(board) = board_of(&mv.fen_after) else {
            if mv.san.ends_with('#') {
                found.push(("checkmate", mv.ply));
            }
            continue;
        };
        if mv.san.ends_with('#') {
            found.push(("checkmate", mv.ply));
            check_themes(&board, mv, &mut found);
            mate_themes(&board, mv, &mut found);
        } else if mv.san.contains('+') {
            check_themes(&board, mv, &mut found);
        }
    }

    if opposite_castling(&game.moves) {
        found.push(("opposite-castling", 0));
    }
    let stalemate = || board_of(&last.fen_after).is_some_and(|board| board.is_stalemate());
    if game.result == "1/2-1/2" && stalemate() {
        found.push(("stalemate", last.ply));
    }
    if game.start_fen.is_none()
        && matches!(game.result.as_str(), "1-0" | "0-1")
        && game.moves.len() <= MINIATURE_MOVES * 2
    {
        found.push(("miniature", 0));
    }
    let ending = classify_endgame(game);
    if ending.reached && ending.opposite_bishops {
        found.push(("opposite-bishops", ending.ply));
    }
    found
}

/// A FEN that does not parse is reported elsewhere; here it proves nothing.
fn board_of(fen: &str) -> Option<Board> {
    Board::from_fen(fen).ok()
}

fn mate_themes(board: &Board, mv: &Move, found: &mut Found) {
    let checkers = board.checkers();
    let (Some(king), 1) = (board.king(board.turn), checkers.count_ones()) else { return };
    match board.piece_type_at(checkers.trailing_zeros() as Square) {
        Some(PieceType::Knight) if is_smothered(board, king) => {
            found.push(("smothered-mate", mv.ply));
        }
        Some(PieceType::Rook | PieceType::Queen) if is_back_rank(board, king) => {
            found.push(("back-rank-mate", mv.ply));
        }
        _ => {}
    }
}

fn check_themes(board: &Board, mv: &Move, found: &mut Found) {
    let checkers = board.checkers();
    if checkers.count_ones() == 2 {
        found.push(("double-check", mv.ply));
    }
    // Discovered: a checking piece is not the one that just moved.
    let Some(mut landed) = landing_square(mv) else { return };
    if mv.san.starts_with("O-O") {
        // The piece that checks after castling is the rook.
        let file = if mv.san.starts_with("O-O-O") { 3 } else { 5 };
        landed = square(file, rank_of(landed));
    }
    if scan_forward(checkers).any(|checker| checker != landed) {
        found.push(("discovered-check", mv.ply));
    }
}

fn landing_square(mv: &Move) -> Option<Square> {
    parse_square(mv.uci.get(2..4)?)
}

/// Every square around the mated king holds one of its own men.
fn is_smothered(board: &Board, king: Square) -> bool {
    king_attacks(king) & !board.occupied_by(board.turn) == 0
}

/// The king sits on its first rank behind its own men. Without the second
/// test, technique on an empty board would count as the motif.
fn is_back_rank(board: &Board, king: Square) -> bool {
    let white = board.turn.is_white();
    let (home, front) = if white { (0, 1) } else { (7, 6) };
    let files = file_of(king).saturating_sub(1)..=(file_of(king) + 1).min(7);
    rank_of(king) == home
        && files
            .map(|file| square(file, front))
            .all(|sq| board.piece_at(sq).is_some_and(|piece| piece.color == board.turn))
}

/// A pawn capture onto a square that was empty before the move.
fn is_en_passant(game: &Game, index: usize) -> bool {
    let mv = &game.moves[index];
    if !mv.san.contains('x') || !mv.san.starts_with(char::is_lowercase) {
        return false;
    }
    let before = match index {
        0 => game.start_fen.as_deref().filter(|fen| !fen.is_empty()).unwrap_or(STARTING_FEN),
        _ => &game.moves[index - 1].fen_after,
    };
    let Some((board, target)) = board_of(before).zip(landing_square(mv)) else { return false };
    board.piece_at(target).is_none()
}

/// One side castled short, the other long.
fn opposite_castling(moves: &[Move]) -> bool {
    let first = |white: bool| {
        moves
            .iter()
            .filter(|mv| mv.is_white() == white)
            .map(|mv| mv.san.trim_end_matches(['+', '#']))
            .find(|san| matches!(*san, "O-O" | "O-O-O"))
    };
    matches!((first(true), first(false)), (Some(white), Some(black)) if white != black)
}
