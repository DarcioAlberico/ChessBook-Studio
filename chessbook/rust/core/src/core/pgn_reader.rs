//! Reading PGN text into a tree of moves.
//!
//! A port of `chess.pgn.read_game` from `python-chess` 1.11 (Niklas Fiekas,
//! GPL-3.0-or-later). It is forgiving in the same places: tokens it cannot
//! parse are skipped, and errors are collected on the game.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::game::{SEVEN_TAG_ROSTER, Texts};
use crate::board::{Board, Move, STARTING_FEN};
use crate::error::{Error, Result};
use crate::pystr;

/// Variations nested deeper than this are refused rather than followed.
const MAX_DEPTH: usize = 400;

static TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\[([A-Za-z0-9][A-Za-z0-9_+#=:-]*)\s+"([^\r]*)"\]\s*$"#).unwrap()
});

static MOVETEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?sx)
        (
            [NBKRQ]?[a-h]?[1-8]?[\-x]?[a-h][1-8](?:=?[nbrqkNBRQK])?
            |[PNBRQK]?@[a-h][1-8]
            |--
            |Z0
            |0000
            |@@@@
            |O-O(?:-O)?
            |0-0(?:-0)?
        )
        |(\{.*)
        |(;.*)
        |(\$[0-9]+)
        |(\()
        |(\))
        |(\*|1-0|0-1|1/2-1/2)
        |([\?!]{1,2})",
    )
    .unwrap()
});

/// One position in the tree. Node 0 is the game itself.
#[derive(Debug, Default)]
pub struct Node {
    pub mv: Option<Move>,
    pub comment: String,
    pub starting_comment: String,
    pub nags: BTreeSet<i64>,
    /// The main continuation first, then its alternatives.
    pub variations: Vec<usize>,
    parent: Option<usize>,
}

#[derive(Debug)]
pub struct RawGame {
    pub headers: Texts,
    pub nodes: Vec<Node>,
    pub errors: Vec<Error>,
}

impl RawGame {
    fn new() -> RawGame {
        let headers = SEVEN_TAG_ROSTER
            .iter()
            .map(|&tag| {
                let value = match tag {
                    "Date" => "????.??.??",
                    "Result" => "*",
                    _ => "?",
                };
                (tag.to_string(), value.to_string())
            })
            .collect();
        RawGame { headers, nodes: vec![Node::default()], errors: Vec::new() }
    }

    /// The position the game starts from.
    pub fn board(&self) -> Result<Board> {
        let chess960 = self.check_variant()?;
        let fen = self.headers.get("FEN").map_or(STARTING_FEN, String::as_str);
        let mut board = Board::from_fen_960(fen, chess960)?;
        board.chess960 |= board.has_chess960_castling_rights();
        Ok(board)
    }

    /// Whether the Variant tag means Chess960; an error for an unknown variant.
    ///
    /// Other known variants are read on an ordinary board: most of their moves
    /// are ordinary moves, and those that are not are reported one by one.
    fn check_variant(&self) -> Result<bool> {
        let Some(variant) = self.headers.get("Variant") else { return Ok(false) };
        match variant.to_lowercase().as_str() {
            "chess960" | "chess 960" | "fischerandom" | "fischerrandom" | "fischer random" => {
                Ok(true)
            }
            "wild/0" | "wild/1" | "wild/2" | "wild/3" | "wild/4" | "wild/5" | "wild/6"
            | "wild/7" | "wild/8" | "wild/8a" | "standard" | "chess" | "classical" | "normal"
            | "illegal" | "from position" | "suicide" | "suicide chess" | "giveaway"
            | "giveaway chess" | "give away" | "give away chess" | "antichess" | "anti chess"
            | "anti" | "atomic" | "atom" | "atomic chess" | "king of the hill" | "koth"
            | "kingofthehill" | "racing kings" | "racing" | "race" | "racingkings" | "horde"
            | "horde chess" | "three-check" | "three check" | "threecheck"
            | "three check chess" | "3-check" | "3 check" | "3check" | "crazyhouse"
            | "crazy house" | "house" | "zh" => Ok(false),
            _ => Err(Error::value(format!("unsupported variant: {variant}"))),
        }
    }
}

/// Lines of a text, each with its line feed, as a text file hands them out.
struct Lines<'a> {
    rest: &'a str,
}

impl<'a> Lines<'a> {
    /// The next line, or an empty string at the end.
    fn next(&mut self) -> &'a str {
        let end = self.rest.find('\n').map_or(self.rest.len(), |at| at + 1);
        let (line, rest) = self.rest.split_at(end);
        self.rest = rest;
        line
    }
}

/// Reads the games of one text, one at a time.
pub struct Reader<'a> {
    lines: Lines<'a>,
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str) -> Reader<'a> {
        Reader { lines: Lines { rest: text } }
    }

    /// The next game, or `None` at the end of the text.
    pub fn read_game(&mut self) -> Result<Option<RawGame>> {
        let lines = &mut self.lines;
        let is_comment = |line: &str| line.starts_with(['%', ';']);

        let mut line = lines.next().trim_start_matches('\u{feff}');
        while pystr::is_blank_line(line) || is_comment(line) {
            line = lines.next();
        }

        let mut game = None;
        let mut blank_lines = 0;
        while !line.is_empty() {
            if is_comment(line) {
                line = lines.next();
                continue;
            }
            if blank_lines < 1 && pystr::is_blank_line(line) {
                blank_lines += 1;
                line = lines.next();
                continue;
            }
            let game = game.get_or_insert_with(RawGame::new);
            if !line.starts_with('[') {
                break;
            }
            blank_lines = 0;
            // Malformed headers are ignored.
            if let Some(tag) = TAG.captures(line) {
                game.headers.insert(tag[1].to_string(), tag[2].to_string());
            }
            line = lines.next();
        }
        let Some(mut game) = game else { return Ok(None) };

        let board = match game.check_variant() {
            Ok(_) => game.board(),
            Err(error) => {
                game.errors.push(error);
                let fen = game.headers.get("FEN").map_or(STARTING_FEN, String::as_str);
                Board::from_fen(fen)
            }
        };
        match board {
            Ok(board) => read_movetext(&mut game, board, line, lines)?,
            Err(error) => {
                game.errors.push(error);
                skip_movetext(line, lines);
            }
        }
        Ok(Some(game))
    }
}

fn skip_movetext<'a>(mut line: &'a str, lines: &mut Lines<'a>) {
    let mut in_comment = false;
    while !line.is_empty() {
        if !in_comment {
            if pystr::is_blank_line(line) {
                break;
            }
            if line.starts_with('%') {
                line = lines.next();
                continue;
            }
        }
        for c in line.chars() {
            match c {
                '{' => in_comment = true,
                '}' => in_comment = false,
                ';' if !in_comment => break,
                _ => {}
            }
        }
        line = lines.next();
    }
}

/// Builds the tree while the movetext is read.
struct Builder<'g> {
    game: &'g mut RawGame,
    /// The current node of each open line, the innermost last.
    stack: Vec<usize>,
    starting_comment: String,
    in_variation: bool,
}

fn join_comment(present: &mut String, comment: &str) {
    if !present.is_empty() && !comment.is_empty() {
        present.push(' ');
    }
    present.push_str(comment);
}

impl Builder<'_> {
    fn current(&self) -> Result<usize> {
        self.stack
            .last()
            .copied()
            .ok_or_else(|| Error::new("IndexError", "list index out of range"))
    }

    fn begin_variation(&mut self) -> Result<()> {
        let parent = self.game.nodes[self.current()?].parent.ok_or_else(|| {
            Error::new("AssertionError", "begin_variation called, but root node on top of stack")
        })?;
        if self.stack.len() >= MAX_DEPTH {
            return Err(Error::new("RecursionError", "variations are nested too deeply"));
        }
        self.stack.push(parent);
        self.in_variation = false;
        Ok(())
    }

    fn end_variation(&mut self) -> Result<()> {
        match self.stack.pop() {
            Some(_) => Ok(()),
            None => Err(Error::new("IndexError", "pop from empty list")),
        }
    }

    fn comment(&mut self, comment: &str) -> Result<()> {
        // A comment belongs to the move before it, or to the game when nothing
        // was played yet. Otherwise it introduces the variation that follows.
        let at = self.current()?;
        let node = &mut self.game.nodes[at];
        if self.in_variation || (node.parent.is_none() && node.variations.is_empty()) {
            join_comment(&mut node.comment, comment);
        } else {
            join_comment(&mut self.starting_comment, comment);
        }
        Ok(())
    }

    fn nag(&mut self, code: i64) -> Result<()> {
        let at = self.current()?;
        self.game.nodes[at].nags.insert(code);
        Ok(())
    }

    fn play(&mut self, mv: Move) -> Result<()> {
        let parent = self.current()?;
        let id = self.game.nodes.len();
        self.game.nodes.push(Node {
            mv: Some(mv),
            starting_comment: std::mem::take(&mut self.starting_comment),
            parent: Some(parent),
            ..Node::default()
        });
        self.game.nodes[parent].variations.push(id);
        *self.stack.last_mut().expect("current() found an open line") = id;
        self.in_variation = true;
        Ok(())
    }
}

fn read_movetext<'a>(
    game: &mut RawGame,
    board: Board,
    mut line: &'a str,
    lines: &mut Lines<'a>,
) -> Result<()> {
    let mut builder =
        Builder { game, stack: vec![0], starting_comment: String::new(), in_variation: false };
    // For each open line, the positions reached so far; the last is current.
    let mut boards = vec![vec![board]];
    let mut skip_depth = 0;
    let mut fresh_line = true;

    while !line.is_empty() {
        if fresh_line {
            if line.starts_with(['%', ';']) {
                line = lines.next();
                continue;
            }
            if pystr::is_blank_line(line) {
                return Ok(());
            }
        }
        fresh_line = true;

        for found in MOVETEXT.find_iter(line) {
            let token = found.as_str();
            let nag = match token {
                "!" => Some(1),
                "?" => Some(2),
                "!!" => Some(3),
                "??" => Some(4),
                "!?" => Some(5),
                "?!" => Some(6),
                _ => token.strip_prefix('$').map(|code| code.parse().unwrap_or(i64::MAX)),
            };

            if token.starts_with('{') {
                let (comment, rest) = read_comment(token, lines);
                if skip_depth == 0 {
                    builder.comment(&comment)?;
                }
                line = rest;
                fresh_line = false;
                break;
            } else if token == "(" {
                if skip_depth > 0 {
                    skip_depth += 1;
                } else if let [earlier @ .., _] = boards[boards.len() - 1].as_slice()
                    && !earlier.is_empty()
                {
                    let earlier = earlier.to_vec();
                    builder.begin_variation()?;
                    boards.push(earlier);
                }
            } else if token == ")" {
                if skip_depth == 1 {
                    skip_depth = 0;
                    builder.end_variation()?;
                } else if skip_depth > 0 {
                    skip_depth -= 1;
                } else if boards.len() > 1 {
                    builder.end_variation()?;
                    boards.pop();
                }
            } else if skip_depth > 0 {
                continue;
            } else if token.starts_with(';') {
                break;
            } else if let Some(code) = nag {
                builder.nag(code)?;
            } else if matches!(token, "1-0" | "0-1" | "1/2-1/2" | "*") && boards.len() == 1 {
                let result = builder.game.headers.entry("Result".into()).or_default();
                if result == "*" {
                    *result = token.to_string();
                }
            } else {
                let line_boards = boards.last_mut().expect("the main line is always open");
                let current = *line_boards.last().expect("a line starts from a position");
                match current.parse_san(token) {
                    Ok(mv) => {
                        builder.play(mv)?;
                        line_boards.push(current.after(mv)?);
                    }
                    Err(error) => {
                        builder.game.errors.push(error);
                        skip_depth = 1;
                    }
                }
            }
        }
        if fresh_line {
            line = lines.next();
        }
    }
    Ok(())
}

/// Reads on until the comment closes. Returns it, and the rest of its last line.
fn read_comment<'a>(token: &'a str, lines: &mut Lines<'a>) -> (String, &'a str) {
    let mut line = token.strip_prefix("{ ").unwrap_or(&token[1..]);
    let mut comment = String::new();
    while !line.is_empty() {
        if let Some((body, rest)) = line.split_once('}') {
            comment.push_str(body.strip_suffix(' ').unwrap_or(body));
            return (comment, rest);
        }
        comment.push_str(line);
        line = lines.next();
    }
    (comment, "")
}
