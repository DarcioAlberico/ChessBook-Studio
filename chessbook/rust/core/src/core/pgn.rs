//! PGN reading and writing, with what a book needs beyond a game database.
//!
//! One malformed game must never cost the other 9,999 in the file, so problems
//! are collected and reading continues. Markers such as `{[%eval 0.24]}` and
//! ChessBase's `{[#]}` are lifted out of comments, leaving prose a book can
//! set. NAGs come out sorted, so a rebuild of the same file is identical.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use unicode_general_category::{GeneralCategory, get_general_category};

use super::encoding::{self, Encoding};
use super::fen::Severity;
use super::game::{DiagramRequest, Game, Move, MoveAnnotations, SEVEN_TAG_ROSTER, SourceRef};
use super::pgn_reader::{RawGame, Reader};
use crate::board::{Board, STARTING_FEN};
use crate::error::Result;
use crate::json::{Value, json};
use crate::pystr;

macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).unwrap());
    };
}

/// One problem found while reading PGN.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseIssue {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    /// -1 when the problem belongs to no one game.
    pub game_index: i64,
    pub header: &'static str,
}

impl ParseIssue {
    fn new(code: &'static str, severity: Severity, message: String, game_index: i64) -> ParseIssue {
        ParseIssue { code, severity, message, game_index, header: "" }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "code": self.code,
            "severity": self.severity.name(),
            "message": self.message,
            "game_index": self.game_index,
            "header": self.header,
        })
    }
}

/// Everything a parse produced: the games, and what went wrong.
#[derive(Clone, Debug)]
pub struct ParseReport {
    pub games: Vec<Game>,
    pub issues: Vec<ParseIssue>,
    pub encoding: Encoding,
}

impl ParseReport {
    pub fn ok(&self) -> bool {
        self.issues.iter().all(|issue| issue.severity != Severity::Error)
    }

    /// Whether everything in the source was read. Writing the games back over
    /// a source that was not would delete what was missed.
    pub fn lossless(&self) -> bool {
        self.ok() && self.issues.iter().all(|issue| issue.code != "pgn.unparsed_token")
    }

    pub fn to_value(&self) -> Value {
        json!({
            "games": self.games.iter().map(Game::to_value).collect::<Value>(),
            "issues": self.issues.iter().map(ParseIssue::to_value).collect::<Value>(),
            "encoding": self.encoding.name(),
            "ok": self.ok(),
            "lossless": self.lossless(),
            "game_count": self.games.len(),
        })
    }
}

/// Turns every line ending into `\n`.
///
/// PGN is line-oriented: the blank line between the tags and the moves is
/// structural. Old Mac software, and some chess software still, writes bare
/// carriage returns, which would otherwise be one enormous line.
pub fn normalise_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn read_pgn_bytes(data: &[u8], path: &str) -> ParseReport {
    let encoding = encoding::detect(data);
    ParseReport { encoding, ..parse_pgn_text(&encoding.decode(data), path) }
}

pub fn read_pgn_file(path: &str) -> Result<ParseReport> {
    Ok(read_pgn_bytes(&std::fs::read(path)?, path))
}

/// Parses PGN text. A game that cannot be read is reported and skipped.
pub fn parse_pgn_text(text: &str, path: &str) -> ParseReport {
    let text = normalise_newlines(text);
    let mut report =
        ParseReport { games: Vec::new(), issues: Vec::new(), encoding: Encoding::Utf8 };
    report.games = read_games(&text, path, &mut report.issues);

    for token in find_unparsed_tokens(&text) {
        report.issues.push(ParseIssue::new(
            "pgn.unparsed_token",
            Severity::Warning,
            format!(
                "{} sits in the movetext but is not a move. It was dropped, and any move it \
                 stood for is missing.",
                pystr::repr(&token)
            ),
            -1,
        ));
    }
    if report.games.is_empty() && report.issues.is_empty() {
        report.issues.push(ParseIssue::new(
            "pgn.no_games",
            Severity::Warning,
            "No games were found in this PGN.".into(),
            -1,
        ));
    }
    report
}

/// The games of a text whose line endings are already `\n`.
pub fn read_games(text: &str, path: &str, issues: &mut Vec<ParseIssue>) -> Vec<Game> {
    let mut reader = Reader::new(text);
    let mut games = Vec::new();
    for index in 0.. {
        let raw = match reader.read_game() {
            Ok(Some(raw)) => raw,
            Ok(None) => break,
            Err(error) => {
                issues.push(ParseIssue::new(
                    "pgn.unreadable_game",
                    Severity::Error,
                    format!("Game {} could not be read: {error}", index + 1),
                    index,
                ));
                break;
            }
        };
        match convert_game(&raw, index, path, issues) {
            Ok(game) => games.push(game),
            Err(error) => issues.push(ParseIssue::new(
                "pgn.conversion_failed",
                Severity::Error,
                format!("Game {} could not be converted: {error}", index + 1),
                index,
            )),
        }
    }
    games
}

// -- Moves the reader dropped ---------------------------------------------------

pattern!(
    SAN_TOKEN,
    r"^(?:[NBRQK][a-h]?[1-8]?x?[a-h][1-8]|[a-h]x[a-h][1-8](?:=[NBRQK])?|[a-h][1-8](?:=[NBRQK])?|O-O-O|O-O|0-0-0|0-0|--|Z0|0000|@@@@)[+#]?[!?]{0,2}$"
);
pattern!(LINE_COMMENT, r";[^\n]*");
// A `%` in the first column takes its whole line out of the format, and real
// books use it for titles.
pattern!(ESCAPE_LINE, r"(?m)^%[^\n]*$");
pattern!(HEADER_LINE, r"(?m)^[ \t]*\[[^\]]*\][ \t]*\r?$");
pattern!(RESULT, r"1-0|0-1|1/2-1/2|1/2|\*");
pattern!(NAG, r"\$\d+");
pattern!(MOVE_NUMBER, r"\d+\s*\.(?:\s*\.\.)?");
pattern!(SQUARE, r"[a-h][1-8]");
pattern!(SHORT_MOVE, r"^[A-Z][a-z]\d$");

/// Tokens that sit in movetext without being moves. Old PGN and
/// Informant-style sources sprinkle these between moves.
pub const NON_MOVE_TOKENS: [&str; 31] = [
    "e.p.", "ep", "N", "RR", "TN", "D", "=", "+-", "-+", "+/-", "-/+", "+/=", "=/+", "+=", "=+",
    "!", "?", "!!", "??", "!?", "?!", "∞", "±", "∓", "⩲", "⩱", "→", "↑", "⇆", "∆", "⊙",
];

/// Movetext tokens that are not moves and were silently discarded.
///
/// The reader drops tokens it cannot read: `1. e4 Qz9 Nf6` parses to `e4, Nf6`,
/// with Nf6 quietly promoted to Black's reply. For a book that means printing
/// an analysis with a move missing. So the raw movetext is swept for tokens
/// that occupy a move slot but cannot be moves. Each is returned once.
pub fn find_unparsed_tokens(text: &str) -> Vec<String> {
    let mut stripped = strip_brace_comments(text);
    for pattern in [&LINE_COMMENT, &ESCAPE_LINE, &HEADER_LINE, &RESULT, &NAG, &MOVE_NUMBER] {
        stripped = pattern.replace_all(&stripped, " ").into_owned();
    }
    let stripped = stripped.replace(['(', ')'], " ");

    // Prose leaks out of unbalanced braces, so looking like a move is not
    // enough: a lost move stands next to moves, the end, or another lost one.
    let mut seen: Vec<String> = Vec::new();
    let mut run: Vec<&str> = Vec::new();
    let mut after_move = true;
    let mut close = |run: &mut Vec<&str>, after_move: bool| {
        for token in run.drain(..) {
            if after_move && !seen.iter().any(|known| known == token) {
                seen.push(token.to_string());
            }
        }
    };
    for token in pystr::split(&stripped) {
        if NON_MOVE_TOKENS.contains(&token) {
            continue;
        }
        if SAN_TOKEN.is_match(token) {
            close(&mut run, after_move);
            after_move = true;
        } else if token == "%" || looks_like_lost_move(token) {
            run.push(token);
        } else {
            run.clear();
            after_move = false;
        }
    }
    close(&mut run, after_move);
    seen
}

/// Blanks brace comments, treating braces as a depth counter.
///
/// Strict PGN does not nest comments, but editorial PGN often holds a stray
/// brace inside long prose, and prose must not be mistaken for missing moves.
fn strip_brace_comments(text: &str) -> String {
    let mut depth = 0usize;
    text.chars()
        .map(|c| match c {
            '{' => {
                depth += 1;
                ' '
            }
            '}' => {
                depth = depth.saturating_sub(1);
                ' '
            }
            _ if depth > 0 => ' ',
            _ => c,
        })
        .collect()
}

fn looks_like_lost_move(token: &str) -> bool {
    let compact = token.trim_matches(|c| "!?+#=,".contains(c)).replace('\u{200b}', "");
    if compact.starts_with("...") || compact.starts_with('…') {
        return false;
    }
    if compact.chars().any(pystr::is_digit) {
        return SQUARE.is_match(&compact) || SHORT_MOVE.is_match(&compact);
    }
    matches!(pystr::len(&compact), 3 | 4)
        && compact.starts_with('Z')
        && compact.chars().all(pystr::is_alpha)
}

// -- From the reader's tree to the game model -----------------------------------

struct Converter<'a> {
    raw: &'a RawGame,
    issues: &'a mut Vec<ParseIssue>,
    index: i64,
    start_ply: i64,
}

fn convert_game(
    raw: &RawGame,
    index: i64,
    path: &str,
    issues: &mut Vec<ParseIssue>,
) -> Result<Game> {
    let headers: super::game::Texts =
        raw.headers.iter().map(|(tag, value)| (tag.clone(), decode_caret_codes(value))).collect();
    for error in &raw.errors {
        issues.push(ParseIssue::new(
            "pgn.illegal_move",
            Severity::Error,
            format!("Game {}: {error}", index + 1),
            index,
        ));
    }

    let start_fen = headers
        .get("FEN")
        .map(|fen| pystr::strip(fen).to_string())
        .filter(|fen| !fen.is_empty() && fen != STARTING_FEN);
    if start_fen.is_some() && headers.get("SetUp").is_none_or(|tag| pystr::strip(tag) != "1") {
        issues.push(ParseIssue {
            header: "SetUp",
            ..ParseIssue::new(
                "pgn.setup_missing",
                Severity::Warning,
                format!(
                    "Game {} has a FEN header without SetUp \"1\". Some readers will start it \
                     from the initial position.",
                    index + 1
                ),
                index,
            )
        });
    }

    let mut board = raw.board()?;
    let opening = split_comment(&raw.nodes[0].comment);
    let optional = |tag: &str| headers.get(tag).filter(|value| !value.is_empty()).cloned();
    let start_ply = if raw.headers.contains_key("FEN") { board.ply() } else { 0 };
    let moves = Converter { raw, issues, index, start_ply }.line(0, &mut board, 0)?;

    let result = headers.get("Result").cloned().unwrap_or_else(|| "*".into());
    if !matches!(result.as_str(), "1-0" | "0-1" | "1/2-1/2" | "*") {
        issues.push(ParseIssue {
            header: "Result",
            ..ParseIssue::new(
                "pgn.bad_result",
                Severity::Warning,
                format!("Game {} has an unrecognised result {}.", index + 1, pystr::repr(&result)),
                index,
            )
        });
    }
    Ok(Game {
        moves,
        result,
        eco: optional("ECO"),
        opening_name: optional("Opening"),
        source: SourceRef { path: path.into(), game_index: index, line_number: 0 },
        comment_before: opening.prose,
        comment_after: String::new(),
        // A FEN header describes a position that exists before the first move,
        // so it is printed there, marker or not.
        start_diagram: opening.diagram || start_fen.is_some(),
        annotations: opening.annotations,
        start_fen,
        headers,
    })
}

impl Converter<'_> {
    /// The moves that follow a node, advancing `board` through them.
    fn line(&mut self, mut node: usize, board: &mut Board, depth: i64) -> Result<Vec<Move>> {
        let raw = self.raw;
        let mut moves = Vec::new();
        let mut depth = depth;
        while let Some((&child, alternatives)) = raw.nodes[node].variations.split_first() {
            // Alternatives replace `child`, so they branch from before it.
            let variations = alternatives
                .iter()
                .map(|&other| {
                    let mut board = *board;
                    let first = self.make_move(other, &mut board, depth + 1)?;
                    let mut line = vec![first];
                    line.extend(self.line(other, &mut board, depth + 1)?);
                    Ok(line)
                })
                .collect::<Result<_>>()?;
            let mut mv = self.make_move(child, board, depth + 1)?;
            mv.variations = variations;
            moves.push(mv);
            node = child;
            depth += 1;
        }
        Ok(moves)
    }

    /// Turns one node into a move, playing it on `board`.
    fn make_move(&mut self, node: usize, board: &mut Board, depth: i64) -> Result<Move> {
        let node = &self.raw.nodes[node];
        let played = node.mv.unwrap_or(crate::board::Move::NULL);
        let san = board.san(played).unwrap_or_else(|_| {
            let san = played.uci();
            self.issues.push(ParseIssue::new(
                "pgn.unnotatable_move",
                Severity::Warning,
                format!(
                    "Game {}: a move could not be written in algebraic notation and was kept as \
                     {san}.",
                    self.index + 1
                ),
                self.index,
            ));
            san
        });
        // After an illegal move in a variation the reader may have gone on from
        // another position than this line's, and the move has no piece to move.
        board.push(played)?;

        let after = split_comment(&node.comment);
        let before = split_comment(&node.starting_comment);
        Ok(Move {
            san,
            uci: played.uci(),
            fen_after: board.fen(),
            ply: self.start_ply + depth,
            nags: node.nags.iter().copied().collect(),
            comment_before: before.prose,
            comment_after: after.prose,
            variations: Vec::new(),
            diagram: after.diagram.then(|| DiagramRequest::new("pgn")),
            annotations: after.annotations,
            diagram_before: before.diagram,
            annotations_before: before.annotations,
        })
    }
}

// -- Comments -------------------------------------------------------------------

pattern!(MARKER, r"\[%(\w+)\s*([^\]]*)\]");
pattern!(WHITESPACE, r"\s+");
pattern!(PARAGRAPH_BREAK, r"[ \t\x0c\x0b]*\n(?:[ \t\x0c\x0b]*\n)+");

struct Comment {
    prose: String,
    diagram: bool,
    annotations: MoveAnnotations,
}

/// Splits a comment into prose, a diagram request and structured markers.
fn split_comment(raw: &str) -> Comment {
    let mut annotations = MoveAnnotations::default();
    if raw.is_empty() {
        return Comment { prose: String::new(), diagram: false, annotations };
    }
    let text = decode_caret_codes(raw);
    let diagram = text.contains("[#]");
    let text = text.replace("[#]", " ");
    for marker in MARKER.captures_iter(&text) {
        let opcode = marker[1].to_lowercase();
        let value = pystr::strip(&marker[2]);
        let items =
            || value.split(',').map(pystr::strip).filter(|item| !item.is_empty()).map(String::from);
        match opcode.as_str() {
            "emt" => annotations.emt = value.into(),
            "clk" => annotations.clock = value.into(),
            "eval" => annotations.evaluation = value.into(),
            "cal" => annotations.arrows.extend(items()),
            "csl" => annotations.highlights.extend(items()),
            _ => {
                annotations.extra.insert(opcode, value.into());
            }
        }
    }
    Comment { prose: clean_comment(&MARKER.replace_all(&text, " ")), diagram, annotations }
}

/// Collapses white space, keeping blank lines as `\n\n`.
///
/// A single line break is the source file's wrapping. A blank line is an
/// annotator's new paragraph, and layouts print it as one.
pub fn clean_comment(text: &str) -> String {
    let text = normalise_newlines(text);
    let paragraphs: Vec<String> = PARAGRAPH_BREAK
        .split(&text)
        .map(|part| pystr::strip(&WHITESPACE.replace_all(part, " ")).to_string())
        .filter(|part| !part.is_empty())
        .collect();
    paragraphs.join("\n\n")
}

/// The paragraphs of a cleaned comment, none of them empty.
pub fn comment_paragraphs(text: &str) -> Vec<&str> {
    text.split("\n\n").filter(|part| !part.is_empty()).collect()
}

// Two or three digits with no digit after them. The pattern takes in any fourth
// digit so that such a run is seen, and left alone, as a whole.
pattern!(CARET_CODE, r"\^(\d{2,3})(\d*)( ?)");

/// Turns Chess Assistant's `^NNN` byte escapes back into text.
///
/// The number is a Windows-1251 code point. Punctuation comes back as the
/// character it names, `^13` and `^10` as a line break. Codes that read as a
/// letter are glyphs from the program's own font: five are pieces and become
/// the English letter; the rest are evaluation marks whose meaning the font
/// does not publish, and are dropped rather than shown as a stray letter.
pub fn decode_caret_codes(text: &str) -> String {
    if !text.contains('^') {
        return text.into();
    }
    // `^13 ^10` is one line break, not two.
    let mut after_return = None;
    CARET_CODE
        .replace_all(text, |code: &Captures| {
            let whole = code.get(0).expect("group 0 always matches");
            if !code[2].is_empty() {
                return whole.as_str().to_string();
            }
            let follows_return = after_return == Some(whole.start());
            after_return = None;
            // Zero-padded to two digits, so `^013` is not a line break.
            let is_break = code[1].len() == 2;
            match pystr::int(&code[1]).unwrap_or_default() {
                13 if is_break => {
                    after_return = Some(whole.end());
                    "\n".into()
                }
                10 if is_break && follows_return => String::new(),
                10 if is_break => "\n".into(),
                162 => "K".into(),
                163 => "B".into(),
                164 => "N".into(),
                165 => "Q".into(),
                166 => "R".into(),
                9 | 160 => " ".into(),
                173 => String::new(),
                byte @ 32..=255 => caret_char(byte as u8),
                _ => String::new(),
            }
        })
        .into_owned()
}

fn caret_char(byte: u8) -> String {
    use GeneralCategory::*;
    let c = encoding::cp1251(byte);
    let is_letter = matches!(
        get_general_category(c),
        UppercaseLetter | LowercaseLetter | TitlecaseLetter | ModifierLetter | OtherLetter
    );
    if is_letter || c == char::REPLACEMENT_CHARACTER { String::new() } else { c.into() }
}

// -- Writing --------------------------------------------------------------------

/// Writes a game back out: the seven standard tags, the others sorted for
/// stable diffs, then the moves with comments, NAGs and variations restored.
pub fn game_to_pgn(game: &Game, wrap: usize) -> String {
    let mut text = String::new();
    let mut tag_line = |tag: &str, value: &str| {
        let value = value.replace('\\', "\\\\").replace('"', "\\\"");
        text.push_str(&format!("[{tag} \"{value}\"]\n"));
    };
    for tag in SEVEN_TAG_ROSTER {
        let default = match tag {
            "Date" => "????.??.??",
            "Result" => "*",
            _ => "?",
        };
        tag_line(tag, game.headers.get(tag).map_or(default, String::as_str));
    }
    let mut others: Vec<_> =
        game.headers.iter().filter(|(tag, _)| !SEVEN_TAG_ROSTER.contains(&tag.as_str())).collect();
    others.sort();
    for (tag, value) in others {
        tag_line(tag, value);
    }

    let mut tokens = Vec::new();
    let opening = rebuild_comment(game.start_diagram, &game.annotations, &game.comment_before);
    if !opening.is_empty() {
        tokens.push(brace(&opening));
    }
    write_line(&game.moves, &mut tokens);
    tokens.push(game.result.clone());
    text + "\n" + &wrap_tokens(&tokens, wrap) + "\n"
}

fn write_line(moves: &[Move], tokens: &mut Vec<String>) {
    let mut needs_number = true;
    for mv in moves {
        let leading =
            rebuild_comment(mv.diagram_before, &mv.annotations_before, &mv.comment_before);
        if !leading.is_empty() {
            tokens.push(brace(&leading));
            needs_number = true;
        }
        tokens.push(mv.number_prefix(needs_number) + &mv.san);
        needs_number = false;
        tokens.extend(mv.nags.iter().map(|code| format!("${code}")));

        // An automatic diagram belongs to the build that spaced it: written as
        // `[#]` it would come back as the author's request.
        let requested = mv.diagram.as_ref().is_some_and(|diagram| diagram.origin != "auto");
        let trailing = rebuild_comment(requested, &mv.annotations, &mv.comment_after);
        if !trailing.is_empty() {
            tokens.push(brace(&trailing));
            needs_number = true;
        }
        for variation in &mv.variations {
            tokens.push("(".into());
            write_line(variation, tokens);
            tokens.push(")".into());
            needs_number = true;
        }
    }
}

/// Puts the diagram request and markers back in front of the prose.
fn rebuild_comment(diagram: bool, notes: &MoveAnnotations, prose: &str) -> String {
    let mut parts = Vec::new();
    if diagram {
        parts.push("[#]".to_string());
    }
    let arrows = notes.arrows.join(",");
    let highlights = notes.highlights.join(",");
    for (opcode, value) in [
        ("eval", &notes.evaluation),
        ("clk", &notes.clock),
        ("emt", &notes.emt),
        ("cal", &arrows),
        ("csl", &highlights),
    ] {
        if !value.is_empty() {
            parts.push(format!("[%{opcode} {value}]"));
        }
    }
    let mut extra: Vec<_> = notes.extra.iter().collect();
    extra.sort();
    parts.extend(extra.into_iter().map(|(opcode, value)| format!("[%{opcode} {value}]")));
    if !prose.is_empty() {
        parts.push(prose.into());
    }
    parts.join(" ")
}

/// PGN has no escape for a brace: a `}` in the prose would end the comment
/// there and drop the rest, so both become parentheses.
fn brace(comment: &str) -> String {
    format!("{{{}}}", comment.replace('{', "(").replace('}', ")"))
}

/// Joins tokens, wrapping without splitting one. An opening bracket stays with
/// what follows it.
fn wrap_tokens(tokens: &[String], width: usize) -> String {
    let mut text = String::new();
    let mut column = 0;
    for token in tokens {
        let length = pystr::len(token);
        if column > 0 && !text.ends_with('(') {
            if column + 1 + length <= width {
                text.push(' ');
                column += 1;
            } else {
                text.push('\n');
                column = 0;
            }
        }
        text.push_str(token);
        column += length;
    }
    if column == 0 && text.ends_with('\n') {
        // The last token was empty, and an empty line is not printed.
        text.pop();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_move_is_reported() {
        let report = parse_pgn_text("1. e4 Qz9 Nf6 *", "");
        let moves: Vec<_> = report.games[0].moves.iter().map(|mv| mv.san.as_str()).collect();
        assert_eq!(moves, ["e4", "Nf6"]);
        assert_eq!(report.issues[0].code, "pgn.unparsed_token");
        assert!(!report.lossless());
    }

    #[test]
    fn a_game_survives_a_round_trip() {
        let source = "1. e4 {[%clk 0:01:00] Best} (1. d4 d5 (1... Nf6 $14) 2. c4) e5 2. Nf3 $1 *";
        let game = parse_pgn_text(source, "").games.remove(0);
        let again = parse_pgn_text(&game_to_pgn(&game, 80), "").games.remove(0);
        assert_eq!(game, again);
    }

    #[test]
    fn caret_codes_become_text() {
        assert_eq!(decode_caret_codes("a^13 ^10b^166 e1^1234"), "a\nbRe1^1234");
        assert_eq!(decode_caret_codes("^13^10 x^10"), "\nx\n");
    }
}
