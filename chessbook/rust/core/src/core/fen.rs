//! FEN, X-FEN and EPD handling.
//!
//! A book editor feeds this module hand-typed text, text pasted from websites
//! and placements guessed from scanned diagrams. Parsing is lenient and reports
//! structured diagnostics; the caller decides what blocks the user.
//!
//! An `error` means the position cannot be used. A `warning` means it is legal
//! but suspect.

use crate::board::{
    BB_LIGHT_SQUARES, BB_RANK_1, BB_RANK_8, Board, Color, PieceType, STATUS_IMPOSSIBLE_CHECK,
    STATUS_OPPOSITE_CHECK, STATUS_TOO_MANY_CHECKERS, file_of, parse_square, rank_of, scan_forward,
    square, square_distance, square_name,
};
use crate::core::game::Texts;
use crate::error::{Error, Result};
use crate::json::{Value, json};
use crate::pystr;

pub use crate::board::STARTING_FEN;

pub const STARTING_PLACEMENT: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR";
pub const EMPTY_BOARD_FEN: &str = "8/8/8/8/8/8/8/8 w - - 0 1";

/// Castling flag, king's home, rook's home.
const CASTLING_HOMES: [(char, &str, &str); 4] =
    [('K', "e1", "h1"), ('Q', "e1", "a1"), ('k', "e8", "h8"), ('q', "e8", "a8")];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub fn name(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

/// One diagnostic. `code` is stable: the interface translates by it.
#[derive(Clone, Debug, PartialEq)]
pub struct FenIssue {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    pub field: &'static str,
    pub square: Option<String>,
}

impl FenIssue {
    fn error(code: &str, message: impl Into<String>, field: &'static str) -> FenIssue {
        let (code, message) = (code.into(), message.into());
        FenIssue { code, severity: Severity::Error, message, field, square: None }
    }

    fn warning(code: &str, message: impl Into<String>, field: &'static str) -> FenIssue {
        FenIssue { severity: Severity::Warning, ..FenIssue::error(code, message, field) }
    }

    fn at(self, square: impl Into<String>) -> FenIssue {
        FenIssue { square: Some(square.into()), ..self }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "code": self.code,
            "severity": self.severity.name(),
            "message": self.message,
            "field": self.field,
            "square": self.square,
        })
    }
}

/// The result of parsing a FEN.
///
/// `normalized` is missing exactly when a syntax error was found. A position
/// that parses but is illegal still gets one, because the editor needs
/// something to show while the user fixes it.
#[derive(Clone, Debug)]
pub struct FenReport {
    pub source: String,
    pub normalized: Option<String>,
    pub placement: Option<String>,
    pub turn: char,
    pub castling: String,
    pub en_passant: String,
    pub halfmove: i64,
    pub fullmove: i64,
    pub chess960: bool,
    pub issues: Vec<FenIssue>,
    /// Fields that were not in the text, so a guess is never shown as a reading.
    pub inferred_fields: Vec<&'static str>,
}

impl FenReport {
    fn new(source: &str) -> FenReport {
        FenReport {
            source: source.into(),
            normalized: None,
            placement: None,
            turn: 'w',
            castling: "-".into(),
            en_passant: "-".into(),
            halfmove: 0,
            fullmove: 1,
            chess960: false,
            issues: Vec::new(),
            inferred_fields: Vec::new(),
        }
    }

    pub fn errors(&self) -> impl Iterator<Item = &FenIssue> {
        self.issues.iter().filter(|issue| issue.severity == Severity::Error)
    }

    pub fn ok(&self) -> bool {
        self.errors().next().is_none()
    }

    pub fn board(&self) -> Option<Board> {
        Board::from_fen_960(self.normalized.as_deref()?, self.chess960).ok()
    }

    pub fn to_value(&self) -> Value {
        json!({
            "source": self.source,
            "normalized": self.normalized,
            "placement": self.placement,
            "turn": self.turn.to_string(),
            "castling": self.castling,
            "en_passant": self.en_passant,
            "halfmove": self.halfmove,
            "fullmove": self.fullmove,
            "chess960": self.chess960,
            "ok": self.ok(),
            "issues": issues_to_value(&self.issues),
            "inferred_fields": self.inferred_fields,
        })
    }

    /// The error messages in one line, or `fallback` when there are none.
    fn error_text(&self, fallback: &str) -> String {
        let messages: Vec<&str> = self.errors().map(|issue| issue.message.as_str()).collect();
        if messages.is_empty() { fallback.into() } else { messages.join("; ") }
    }
}

fn issues_to_value(issues: &[FenIssue]) -> Value {
    issues.iter().map(FenIssue::to_value).collect()
}

fn unquoted(text: &str) -> Option<&str> {
    ['"', '\''].into_iter().find_map(|quote| text.strip_prefix(quote)?.strip_suffix(quote))
}

/// Parses a FEN, X-FEN or bare placement of 1, 4, 5 or 6 fields.
///
/// `chess960` forces that reading; otherwise it is detected from file-letter
/// castling rights.
pub fn parse_fen(text: &str, chess960: Option<bool>) -> FenReport {
    let mut report = FenReport::new(text);
    let mut cleaned = pystr::strip(text);
    if cleaned.is_empty() {
        report.issues.push(FenIssue::error("fen.empty", "FEN is empty.", "fen"));
        return report;
    }
    // Some sources wrap the FEN in quotes: PGN headers, EPD operands.
    if let Some(inner) = unquoted(cleaned) {
        cleaned = pystr::strip(inner);
    }

    let parts = pystr::split(cleaned);
    if !matches!(parts.len(), 1 | 4..=6) {
        report.issues.push(FenIssue::error(
            "fen.field_count",
            format!("A FEN has 1, 4, 5 or 6 fields; found {}.", parts.len()),
            "fen",
        ));
        return report;
    }

    let Some(placement) = parse_placement(parts[0], &mut report) else { return report };
    report.placement = Some(placement.clone());

    if parts.len() == 1 {
        report.inferred_fields.extend(["turn", "castling", "en_passant", "halfmove", "fullmove"]);
        report.castling = infer_castling_from_placement(&placement);
    } else {
        parse_turn(parts[1], &mut report);
        parse_castling(parts[2], &mut report, chess960);
        parse_en_passant(parts[3], &mut report);
        report.halfmove = parse_clock(parts.get(4), &mut report, "halfmove", "Halfmove", 0, 0);
        report.fullmove = parse_clock(parts.get(5), &mut report, "fullmove", "Fullmove", 1, 1);
    }
    if let Some(forced) = chess960 {
        report.chess960 = forced;
    }
    if report.ok() {
        report.normalized = Some(format!(
            "{placement} {} {} {} {} {}",
            report.turn, report.castling, report.en_passant, report.halfmove, report.fullmove
        ));
    }
    report
}

/// Parses *and* checks the position: kings, checks, pawns, material, castling
/// rights, en passant, and whether promotions could have produced it.
pub fn validate_fen(text: &str, chess960: Option<bool>) -> FenReport {
    let mut report = parse_fen(text, chess960);
    if report.normalized.is_none() {
        return report;
    }
    let Some(board) = report.board() else {
        report.issues.push(FenIssue::error(
            "fen.unreadable",
            "The position could not be reconstructed from this FEN.",
            "fen",
        ));
        return report;
    };
    let kings_adjacent = check_kings(&board, &mut report);
    check_pawns(&board, &mut report);
    check_material(&board, &mut report);
    check_castling_rights(&mut report);
    check_en_passant(&board, &mut report);
    check_status(&board, &mut report, kings_adjacent);
    check_reachability(&board, &mut report);
    report
}

/// Just the piece-placement field.
pub fn placement_of(text: &str) -> Result<String> {
    let report = parse_fen(text, None);
    let error = || Error::value(report.error_text("unparseable FEN"));
    report.placement.clone().ok_or_else(error)
}

/// The five fields after the placement.
#[derive(Clone, Copy)]
pub struct Fields<'a> {
    pub turn: &'a str,
    /// `None` derives the rights from where kings and rooks stand.
    pub castling: Option<&'a str>,
    pub en_passant: &'a str,
    pub halfmove: i64,
    pub fullmove: i64,
}

impl Default for Fields<'_> {
    fn default() -> Self {
        Fields { turn: "w", castling: None, en_passant: "-", halfmove: 0, fullmove: 1 }
    }
}

pub fn fen_from_placement(placement: &str, fields: Fields) -> Result<String> {
    let first = pystr::split(placement).first().copied().unwrap_or("");
    let report = parse_fen(first, None);
    let Some(placement) = &report.placement else {
        return Err(Error::value(report.error_text("unparseable placement")));
    };
    let castling = match fields.castling {
        Some("") => "-".to_string(),
        Some(rights) => rights.to_string(),
        None => infer_castling_from_placement(placement),
    };
    Ok(format!(
        "{placement} {} {castling} {} {} {}",
        fields.turn, fields.en_passant, fields.halfmove, fields.fullmove
    ))
}

/// Guesses castling rights: a king and rook still at home imply the right.
/// Callers must record it as inferred.
pub fn infer_castling_from_placement(placement: &str) -> String {
    let Ok(board) = Board::from_fen(&format!("{placement} w - - 0 1")) else { return "-".into() };
    let rights: String = CASTLING_HOMES
        .into_iter()
        .filter(|(flag, king, rook)| {
            let color = Color::from_white(flag.is_ascii_uppercase());
            stands(&board, king, PieceType::King, color)
                && stands(&board, rook, PieceType::Rook, color)
        })
        .map(|(flag, _, _)| flag)
        .collect();
    if rights.is_empty() { "-".into() } else { rights }
}

fn stands(board: &Board, name: &str, kind: PieceType, color: Color) -> bool {
    parse_square(name)
        .and_then(|sq| board.piece_at(sq))
        .is_some_and(|piece| piece.kind == kind && piece.color == color)
}

// -- EPD, used by puzzle and endgame books ------------------------------------

/// An EPD line: a position plus opcodes with their raw operand text.
#[derive(Clone, Debug)]
pub struct EpdRecord {
    pub placement: String,
    pub turn: char,
    pub castling: String,
    pub en_passant: String,
    pub operations: Texts,
    pub issues: Vec<FenIssue>,
}

impl EpdRecord {
    pub fn ok(&self) -> bool {
        self.issues.iter().all(|issue| issue.severity != Severity::Error)
    }

    /// The position as six fields, using `hmvc` and `fmvn` when present.
    pub fn fen(&self) -> String {
        let count = |opcode: &str, default| {
            self.operations
                .get(opcode)
                .and_then(|raw| pystr::int(strip_quotes(raw)))
                .unwrap_or(default)
        };
        format!(
            "{} {} {} {} {} {}",
            self.placement,
            self.turn,
            self.castling,
            self.en_passant,
            count("hmvc", 0),
            count("fmvn", 1)
        )
    }

    pub fn identifier(&self) -> Option<&str> {
        self.operations.get("id").map(|raw| strip_quotes(raw))
    }

    pub fn best_moves(&self) -> Vec<&str> {
        self.operations.get("bm").map_or_else(Vec::new, |raw| pystr::split(raw))
    }

    pub fn to_value(&self) -> Value {
        json!({
            "fen": self.fen(),
            "placement": self.placement,
            "operations": self.operations.iter()
                .map(|(opcode, operand)| (opcode.clone(), Value::from(operand.as_str())))
                .collect::<Value>(),
            "id": self.identifier(),
            "best_moves": self.best_moves(),
            "ok": self.ok(),
            "issues": issues_to_value(&self.issues),
        })
    }
}

fn strip_quotes(text: &str) -> &str {
    let text = pystr::strip(text);
    unquoted(text).unwrap_or(text)
}

pub fn parse_epd(text: &str) -> EpdRecord {
    let parts = pystr::split(text);
    if parts.len() < 4 {
        return EpdRecord {
            placement: String::new(),
            turn: 'w',
            castling: "-".into(),
            en_passant: "-".into(),
            operations: Texts::new(),
            issues: vec![FenIssue::error(
                "epd.truncated",
                "An EPD needs at least placement, side to move, castling and en passant.",
                "epd",
            )],
        };
    }
    // Everything after the fourth field, with its spacing intact.
    let mut rest = pystr::strip(text);
    for part in &parts[..4] {
        rest = rest[part.len()..].trim_start_matches(pystr::is_space);
    }
    let report = parse_fen(&parts[..4].join(" "), None);
    EpdRecord {
        placement: report.placement.unwrap_or_default(),
        turn: report.turn,
        castling: report.castling,
        en_passant: report.en_passant,
        operations: parse_epd_operations(rest),
        issues: report.issues,
    }
}

/// Splits `opcode operand;` pairs. A semicolon inside quotes ends nothing.
fn parse_epd_operations(raw: &str) -> Texts {
    let mut operations = Texts::new();
    let mut in_quotes = false;
    let chunks = raw.split(|c| {
        in_quotes ^= c == '"';
        c == ';' && !in_quotes
    });
    for chunk in chunks {
        let chunk = pystr::strip(chunk);
        if chunk.is_empty() {
            continue;
        }
        let (opcode, operand) = chunk.split_once(' ').unwrap_or((chunk, ""));
        operations.insert(pystr::strip(opcode).into(), pystr::strip(operand).into());
    }
    operations
}

// -- Fields -------------------------------------------------------------------

fn parse_placement(raw: &str, report: &mut FenReport) -> Option<String> {
    let ranks: Vec<&str> = raw.split('/').collect();
    let mut fail = |code: &str, message: String| {
        report.issues.push(FenIssue::error(code, message, "placement"));
        None
    };
    if ranks.len() != 8 {
        return fail(
            "placement.rank_count",
            format!("Placement must have 8 ranks separated by '/'; found {}.", ranks.len()),
        );
    }

    let mut canonical = Vec::with_capacity(8);
    let mut warnings = Vec::new();
    for (index, rank) in ranks.into_iter().enumerate() {
        let name = 8 - index;
        let is_piece = |c: char| "pnbrqkPNBRQK".contains(c);
        let problem = if rank.is_empty() {
            Some(("placement.empty_rank", format!("Rank {name} is empty.")))
        } else if !rank.chars().all(|c| is_piece(c) || ('1'..='8').contains(&c)) {
            let mut bad: Vec<char> =
                rank.chars().filter(|&c| !is_piece(c) && !pystr::is_digit(c)).collect();
            bad.sort_unstable();
            bad.dedup();
            let bad: Vec<String> = bad.iter().map(|c| pystr::repr(&c.to_string())).collect();
            Some(("placement.bad_character", format!("Rank {name} contains {}.", bad.join(", "))))
        } else {
            None
        };
        if let Some((code, message)) = problem {
            report.issues.append(&mut warnings);
            report.issues.push(FenIssue::error(code, message, "placement"));
            return None;
        }

        let (mut squares, mut run, mut split_run) = (0, 0, false);
        let mut out = String::new();
        for c in rank.chars() {
            if let Some(count) = c.to_digit(10) {
                split_run |= run > 0;
                run += count;
                squares += count;
            } else {
                if run > 0 {
                    out.push_str(&run.to_string());
                    run = 0;
                }
                out.push(c);
                squares += 1;
            }
        }
        if run > 0 {
            out.push_str(&run.to_string());
        }
        if squares != 8 {
            report.issues.append(&mut warnings);
            report.issues.push(FenIssue::error(
                "placement.rank_width",
                format!("Rank {name} covers {squares} squares instead of 8."),
                "placement",
            ));
            return None;
        }
        if split_run {
            // "44" instead of "8": seen in the wild, accepted and rewritten.
            warnings.push(FenIssue::warning(
                "placement.non_canonical_run",
                format!("Rank {name} uses consecutive digits; normalized."),
                "placement",
            ));
        }
        canonical.push(out);
    }
    report.issues.append(&mut warnings);
    Some(canonical.join("/"))
}

fn parse_turn(raw: &str, report: &mut FenReport) {
    match raw {
        "w" | "W" => report.turn = 'w',
        "b" | "B" => report.turn = 'b',
        _ => report.issues.push(FenIssue::error(
            "turn.invalid",
            format!("Side to move must be 'w' or 'b'; found {}.", pystr::repr(raw)),
            "turn",
        )),
    }
}

fn parse_castling(raw: &str, report: &mut FenReport, chess960: Option<bool>) {
    if raw == "-" {
        return;
    }
    if raw.chars().all(|c| "KQkq".contains(c)) {
        let mut seen = String::new();
        for flag in raw.chars() {
            if seen.contains(flag) {
                report.issues.push(FenIssue::warning(
                    "castling.duplicate",
                    format!("Castling flag '{flag}' appears more than once."),
                    "castling",
                ));
            } else {
                seen.push(flag);
            }
        }
        report.castling = "KQkq".chars().filter(|&flag| seen.contains(flag)).collect();
    } else if raw.chars().all(|c| "ABCDEFGHabcdefghKQkq".contains(c)) {
        // File letters mean Shredder-FEN or X-FEN, so this is Chess960.
        report.castling = raw.into();
        report.chess960 |= chess960.is_none();
    } else {
        report.issues.push(FenIssue::error(
            "castling.invalid",
            format!(
                "Castling field must be '-' or a combination of KQkq; found {}.",
                pystr::repr(raw)
            ),
            "castling",
        ));
    }
}

fn parse_en_passant(raw: &str, report: &mut FenReport) {
    if raw == "-" {
        return;
    }
    let lowered = raw.to_lowercase();
    report.issues.push(match parse_square(&lowered) {
        Some(sq) if matches!(rank_of(sq), 2 | 5) => {
            report.en_passant = lowered;
            return;
        }
        Some(_) => FenIssue::error(
            "en_passant.wrong_rank",
            format!("An en passant square is on rank 3 or 6; found {}.", pystr::repr(raw)),
            "en_passant",
        )
        .at(lowered),
        None => FenIssue::error(
            "en_passant.invalid",
            format!(
                "En passant field must be '-' or a square like 'e3'; found {}.",
                pystr::repr(raw)
            ),
            "en_passant",
        ),
    });
}

fn parse_clock(
    raw: Option<&&str>,
    report: &mut FenReport,
    field: &'static str,
    label: &str,
    minimum: i64,
    default: i64,
) -> i64 {
    let Some(raw) = raw else {
        report.inferred_fields.push(field);
        return default;
    };
    let Some(value) = pystr::int(raw) else {
        report.issues.push(FenIssue::warning(
            &format!("{field}.invalid"),
            format!("{label} counter must be a number; found {}. Using default.", pystr::repr(raw)),
            field,
        ));
        report.inferred_fields.push(field);
        return default;
    };
    if value < minimum {
        report.issues.push(FenIssue::warning(
            &format!("{field}.out_of_range"),
            format!("{label} counter must be at least {minimum}; found {value}."),
            field,
        ));
    }
    value.max(minimum)
}

// -- The position itself ------------------------------------------------------

/// Checks king count and adjacency. True when the kings touch.
fn check_kings(board: &Board, report: &mut FenReport) -> bool {
    for color in Color::BOTH {
        let kings = board.pieces(PieceType::King, color);
        match kings.count_ones() {
            0 => report.issues.push(FenIssue::error(
                "kings.missing",
                format!("{} has no king.", color.name()),
                "placement",
            )),
            1 => {}
            count => report.issues.push(
                FenIssue::error(
                    "kings.too_many",
                    format!("{} has {count} kings.", color.name()),
                    "placement",
                )
                .at(square_name(kings.trailing_zeros() as u8)),
            ),
        }
    }
    let (Some(white), Some(black)) = (board.king(Color::White), board.king(Color::Black)) else {
        return false;
    };
    let adjacent = square_distance(white, black) <= 1;
    if adjacent {
        report.issues.push(
            FenIssue::error("kings.adjacent", "The kings stand next to each other.", "placement")
                .at(square_name(white)),
        );
    }
    adjacent
}

fn check_pawns(board: &Board, report: &mut FenReport) {
    for sq in scan_forward(board.of_kind(PieceType::Pawn) & (BB_RANK_1 | BB_RANK_8)) {
        let colour = board.piece_at(sq).map_or(Color::Black, |piece| piece.color);
        report.issues.push(
            FenIssue::error(
                "pawns.on_back_rank",
                format!("A {} pawn stands on {}.", colour.name().to_lowercase(), square_name(sq)),
                "placement",
            )
            .at(square_name(sq)),
        );
    }
    for color in Color::BOTH {
        let count = board.count(PieceType::Pawn, color);
        if count > 8 {
            report.issues.push(FenIssue::error(
                "pawns.too_many",
                format!("{} has {count} pawns.", color.name()),
                "placement",
            ));
        }
    }
}

fn check_material(board: &Board, report: &mut FenReport) {
    for color in Color::BOTH {
        let count = board.occupied_by(color).count_ones();
        if count > 16 {
            report.issues.push(FenIssue::error(
                "material.too_many_pieces",
                format!("{} has {count} pieces.", color.name()),
                "placement",
            ));
        }
    }
}

fn check_castling_rights(report: &mut FenReport) {
    let Some(placement) = report.placement.as_ref().filter(|_| !report.chess960) else { return };
    let Ok(board) = Board::from_fen(&format!("{placement} w - - 0 1")) else { return };
    for (flag, king, rook) in CASTLING_HOMES {
        if !report.castling.contains(flag) {
            continue;
        }
        let color = Color::from_white(flag.is_ascii_uppercase());
        let side = color.name().to_lowercase();
        if !stands(&board, king, PieceType::King, color) {
            report.issues.push(
                FenIssue::error(
                    "castling.no_king",
                    format!("Castling right '{flag}' needs the {side} king on {king}."),
                    "castling",
                )
                .at(king),
            );
        } else if !stands(&board, rook, PieceType::Rook, color) {
            report.issues.push(
                FenIssue::error(
                    "castling.no_rook",
                    format!("Castling right '{flag}' needs a {side} rook on {rook}."),
                    "castling",
                )
                .at(rook),
            );
        }
    }
}

fn check_en_passant(board: &Board, report: &mut FenReport) {
    let Some(target) = parse_square(&report.en_passant) else { return };
    // Rank 3 means White just moved.
    let mover = Color::from_white(rank_of(target) == 2);
    let name = report.en_passant.clone();
    if report.turn != if mover.is_white() { 'b' } else { 'w' } {
        report.issues.push(
            FenIssue::error(
                "en_passant.wrong_side",
                format!(
                    "En passant square {name} implies {} just moved, so it would be {} to move.",
                    mover.name(),
                    (!mover).name()
                ),
                "en_passant",
            )
            .at(name),
        );
        return;
    }

    // The pawn sits one rank beyond the square it passed over, and left both
    // that square and its origin empty.
    let (pawn_rank, origin_rank) = if mover.is_white() { (3, 1) } else { (4, 6) };
    let pawn = square(file_of(target), pawn_rank);
    for vacated in [target, square(file_of(target), origin_rank)] {
        if board.piece_at(vacated).is_some() {
            let vacated = square_name(vacated);
            report.issues.push(
                FenIssue::error(
                    "en_passant.occupied",
                    format!("En passant square {name} needs {vacated} to be empty."),
                    "en_passant",
                )
                .at(vacated),
            );
            return;
        }
    }
    let pawn = square_name(pawn);
    if !stands(board, &pawn, PieceType::Pawn, mover) {
        report.issues.push(
            FenIssue::error(
                "en_passant.no_pawn",
                format!("En passant square {name} needs a pawn on {pawn}."),
                "en_passant",
            )
            .at(pawn),
        );
    }
}

fn check_status(board: &Board, report: &mut FenReport, kings_adjacent: bool) {
    let status = board.status();
    // Adjacent kings already explain this; do not say it twice.
    if status & STATUS_OPPOSITE_CHECK != 0 && !kings_adjacent {
        let waiting = (!board.turn).name();
        report.issues.push(FenIssue::error(
            "check.side_not_to_move",
            format!("{waiting} is in check but it is not {waiting}'s move."),
            "placement",
        ));
    }
    if status & STATUS_TOO_MANY_CHECKERS != 0 {
        report.issues.push(FenIssue::error(
            "check.too_many_checkers",
            "More pieces give check than any single move could have created.",
            "placement",
        ));
    }
    if status & STATUS_IMPOSSIBLE_CHECK != 0 {
        report.issues.push(FenIssue::error(
            "check.impossible",
            "This check could not have arisen from a legal move.",
            "placement",
        ));
    }
}

/// Warns when promotions could not have produced the material.
///
/// Every piece beyond the starting set comes from a missing pawn. Bishops count
/// by square colour: a second light-squared one is itself a promotion.
fn check_reachability(board: &Board, report: &mut FenReport) {
    for color in Color::BOTH {
        let beyond = |kind, start: u32| board.count(kind, color).saturating_sub(start);
        let bishops = board.pieces(PieceType::Bishop, color);
        let light = (bishops & BB_LIGHT_SQUARES).count_ones();
        let dark = bishops.count_ones() - light;
        let extra = beyond(PieceType::Queen, 1)
            + beyond(PieceType::Rook, 2)
            + beyond(PieceType::Knight, 2)
            + light.saturating_sub(1)
            + dark.saturating_sub(1);
        let available = 8 - i64::from(board.count(PieceType::Pawn, color));
        if i64::from(extra) > available {
            report.issues.push(FenIssue::warning(
                "material.unreachable",
                format!(
                    "{} would need {extra} promotions but only {available} pawns are missing.",
                    color.name()
                ),
                "placement",
            ));
        }
    }
}
