//! Where in the game is the caret?
//!
//! The PGN tab shows a board next to the text: put the cursor after `24. Nxe6`
//! and that is the position on it. A caret inside `(12. Bc4 e5)` looks at the
//! variation, the offset selects a game before it selects a move, and a move
//! that is still being typed keeps the last position that was real.

use std::sync::LazyLock;

use regex::Regex;

use super::pgn::NON_MOVE_TOKENS;
use crate::board::{Board, STARTING_FEN};
use crate::json::{Value, json};
use crate::pystr;

static TAG_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\s*\[\s*(\w+)\s*"((?:[^"\\]|\\.)*)"\s*\]\s*$"#).unwrap());
static MOVE_NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+\.*$").unwrap());
static NAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\$\d+$").unwrap());
/// What files glue onto a move: `12...Nf6` in front, `Nf3!?` or `Nf3$1` behind.
static DECORATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d*\.+|(?:\$\d+|[!?])+$").unwrap());

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaretPosition {
    /// Always a full FEN; before any move, the game's starting position.
    pub fen: String,
    pub game_index: i64,
    /// Plies from the game's own start.
    pub ply: usize,
    /// The move that led here. Empty at the start of a game.
    pub san: String,
    pub in_variation: bool,
    /// The token replay stopped on. Normal while a move is being typed.
    pub unread_token: String,
}

impl CaretPosition {
    fn start(fen: &str, game_index: i64) -> CaretPosition {
        CaretPosition {
            fen: fen.into(),
            game_index,
            ply: 0,
            san: String::new(),
            in_variation: false,
            unread_token: String::new(),
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "fen": self.fen,
            "game_index": self.game_index,
            "ply": self.ply,
            "san": self.san,
            "in_variation": self.in_variation,
            "unread_token": self.unread_token,
        })
    }
}

/// Resolves an offset, in characters, to a position. Offsets are clamped.
pub fn resolve_caret(text: &str, offset: i64) -> CaretPosition {
    if text.is_empty() {
        return CaretPosition::start(STARTING_FEN, 0);
    }
    let offset = match usize::try_from(offset) {
        Ok(offset) => text.char_indices().nth(offset).map_or(text.len(), |(at, _)| at),
        Err(_) => 0,
    };
    let (game_start, game_index) = locate_game(text, offset);
    let game = &text[game_start..];
    let start_fen = start_fen(game);
    let movetext_start = game_start + tag_section_length(game);
    if movetext_start > offset {
        // Still in the headers: the game has not started.
        return CaretPosition::start(&start_fen, game_index);
    }
    replay(&text[movetext_start..offset], &start_fen, game_index)
}

/// Start and index of the game at `offset`.
///
/// A tag line that follows movetext begins a new game. Testing for `[Event`
/// would lose the games that real files ship without one.
fn locate_game(text: &str, offset: usize) -> (usize, i64) {
    let (mut game_start, mut game_index) = (0, 0);
    let mut seen_movetext = false;
    let mut position = 0;
    for line in pystr::lines_with_ends(text) {
        let line_start = position;
        position += line.len();
        if pystr::strip(line).is_empty() {
            continue;
        }
        if !TAG_LINE.is_match(line) {
            seen_movetext = true;
        } else if seen_movetext {
            if line_start > offset {
                break;
            }
            game_start = line_start;
            game_index += 1;
            seen_movetext = false;
        }
    }
    (game_start, game_index)
}

fn tag_section_length(game: &str) -> usize {
    pystr::lines_with_ends(game)
        .take_while(|line| pystr::strip(line).is_empty() || TAG_LINE.is_match(line))
        .map(str::len)
        .sum()
}

/// The game's FEN header, or the initial array.
///
/// A malformed one falls back too: reporting it is the validator's job, and a
/// tab that shows no board because of it is no use for fixing it.
fn start_fen(game: &str) -> String {
    for line in pystr::lines_with_ends(game) {
        if pystr::strip(line).is_empty() {
            continue;
        }
        let Some(tag) = TAG_LINE.captures(line) else { break };
        if tag[1].eq_ignore_ascii_case("fen") {
            let fen = tag[2].replace("\\\"", "\"").replace("\\\\", "\\");
            return Board::from_fen(&fen).map_or_else(|_| STARTING_FEN.into(), |board| board.fen());
        }
    }
    STARTING_FEN.into()
}

/// A line being replayed: every position so far, and the last move's SAN.
#[derive(Clone)]
struct Line {
    boards: Vec<Board>,
    san: String,
}

impl Line {
    fn board(&self) -> &Board {
        self.boards.last().expect("a line starts from a position")
    }
}

fn replay(movetext: &str, start_fen: &str, game_index: i64) -> CaretPosition {
    let board = Board::from_fen(start_fen).unwrap_or_default();
    let mut line = Line { boards: vec![board], san: String::new() };
    let mut set_aside: Vec<Line> = Vec::new();
    let mut unread = "";

    for token in tokens(movetext) {
        match token {
            "(" => {
                set_aside.push(line.clone());
                // A variation replaces the move just played, so take it back.
                if line.boards.len() > 1 {
                    line.boards.pop();
                    line.san.clear();
                }
                continue;
            }
            ")" => {
                if let Some(outer) = set_aside.pop() {
                    line = outer;
                }
                continue;
            }
            _ => {}
        }
        let san = DECORATION.replace_all(token, "");
        if san.is_empty() || is_noise(token) || is_noise(&san) {
            continue;
        }
        let Ok(next) = line.board().parse_san(&san).and_then(|mv| line.board().after(mv)) else {
            unread = token;
            break;
        };
        line.boards.push(next);
        line.san = san.into_owned();
    }

    CaretPosition {
        fen: line.board().fen(),
        game_index,
        ply: line.boards.len() - 1,
        san: line.san,
        in_variation: !set_aside.is_empty(),
        unread_token: unread.into(),
    }
}

/// A token that belongs in movetext but is not a move.
fn is_noise(token: &str) -> bool {
    MOVE_NUMBER.is_match(token)
        || NAG.is_match(token)
        || matches!(token, "1-0" | "0-1" | "1/2-1/2" | "1/2" | "*")
        || NON_MOVE_TOKENS.contains(&token)
}

/// Moves and brackets. Comments are dropped, an unterminated one included: a
/// caret inside prose looks at the position before the comment opened.
fn tokens(movetext: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut rest = movetext;
    let mut line_start = true;
    let skip_past = |text: &'_ str, end: char| text.find(end).map_or(text.len(), |at| at + 1);
    while let Some(c) = rest.chars().next() {
        let length = match c {
            _ if pystr::is_space(c) => c.len_utf8(),
            '{' => skip_past(rest, '}'),
            ';' => skip_past(rest, '\n'),
            '%' if line_start => skip_past(rest, '\n'),
            '(' | ')' => {
                tokens.push(&rest[..1]);
                1
            }
            // Two are reserved by the standard; the third closes a comment
            // that is not open.
            '<' | '>' | '}' => 1,
            _ => {
                let end =
                    rest.find(|c| pystr::is_space(c) || "(){};".contains(c)).unwrap_or(rest.len());
                tokens.push(&rest[..end]);
                end
            }
        };
        line_start = rest[..length].ends_with('\n');
        rest = &rest[length..];
    }
    tokens
}
