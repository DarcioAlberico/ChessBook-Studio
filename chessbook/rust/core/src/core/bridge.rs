//! The C++ layer's calls about positions, games and notation.
//!
//! The board widget owns pixels and mouse events and knows nothing of chess:
//! legality, promotion and the state of the game are all asked here.

use super::game::Game;
use super::{caret, desk, eco, endgame, fen, pgn, san, themes};
use crate::base64;
use crate::board::{Board, Move, PieceType, Square, parse_square, rank_of, square, square_name};
use crate::bridge::refusal;
use crate::error::{Error, Result};
use crate::json::{self, Get, Value, integer_of, json, truthy};
use crate::pystr;

pub fn call(name: &str, request: &Value) -> Option<Result<Value>> {
    Some(match name {
        "position" => with_board(request, position),
        "destinations" => with_board(request, destinations),
        "apply_move" => with_board(request, apply_move),
        "setup_position" => Ok(setup_position(request)),
        "validate_fen" => {
            Ok(json!({"report": fen::validate_fen(&request.text("text"), None).to_value()}))
        }
        "parse_epd" => Ok(json!({"record": fen::parse_epd(&request.text("text")).to_value()})),
        "translate_notation" => Ok(translate_notation(request)),
        "parse_pgn" => parse_pgn(request),
        "caret_position" => {
            let offset = match request.field("offset") {
                Value::Null => Some(0),
                offset => integer_of(offset),
            };
            offset.ok_or_else(|| Error::value("the offset is not a number")).map(|offset| {
                let caret = caret::resolve_caret(&request.text("text"), offset);
                let mut reply = caret.to_value();
                if !caret.san.is_empty() {
                    reply["label"] = desk::numbered(caret.ply as i64, &caret.san).into();
                }
                reply
            })
        }
        "game_to_pgn" => {
            let game = Game::from_value(request.field("game"));
            let wrap = Some(request.integer("wrap", 80)).filter(|wrap| *wrap != 0).unwrap_or(80);
            Ok(json!({"pgn": pgn::game_to_pgn(&game, wrap.max(0) as usize)}))
        }
        "classify_game" => Ok(classify_game(request)),
        "edit_game" => Ok(match super::api::edit_game(request) {
            Ok(result) => json!({"result": result}),
            Err(error) => refusal(error.message),
        }),
        "move_rows" => {
            Ok(json!({"rows": desk::move_rows(&Game::from_value(request.field("game")))}))
        }
        "annotate_game" => Ok(desk::annotate(request)),
        "filter_games" => Ok(desk::filter_games(request)),
        "join_pgn" => Ok(json!({"pgn": desk::join_pgn(&request.texts("texts"))})),
        _ => return None,
    })
}

/// The position to work on. Nothing at all is the initial array, and a bare
/// placement is what the widget has while pieces are being arranged.
fn with_board(request: &Value, run: fn(&Value, Board) -> Value) -> Result<Value> {
    let text = request.text("fen");
    let text = pystr::strip(&text);
    if text.is_empty() {
        return Ok(run(request, Board::default()));
    }
    let placement = pystr::split(text)[0];
    let board =
        Board::from_fen(text).or_else(|_| Board::from_fen(&format!("{placement} w - - 0 1")));
    Ok(match board {
        Ok(board) => run(request, board),
        Err(error) => refusal(format!("unusable FEN: {}", error.message)),
    })
}

fn position(request: &Value, board: Board) -> Value {
    let pieces: json::Map<String, Value> = board
        .piece_map()
        .into_iter()
        .map(|(sq, piece)| (square_name(sq), piece.symbol().to_string().into()))
        .collect();
    let mut reply = json!({
        "fen": board.fen(),
        "pieces": pieces,
        "turn": if board.turn.is_white() { "w" } else { "b" },
        "castling": board.castling_xfen(),
        "fullmove": board.fullmove_number,
        "halfmove": board.halfmove_clock,
        "check": board.is_check(),
        "checkmate": board.is_checkmate(),
        "stalemate": board.is_stalemate(),
        "insufficient_material": board.is_insufficient_material(),
        "game_over": board.is_game_over(),
        "king_square": board.king(board.turn).map(square_name).unwrap_or_default(),
    });
    if let Some(target) = board.ep_square {
        reply["en_passant"] = square_name(target).into();
    }
    if request.flag_or("legal_moves", true) {
        let mut moves: Vec<String> = board.legal_moves().into_iter().map(Move::uci).collect();
        moves.sort_unstable();
        reply["legal_moves"] = moves.into();
    }
    reply
}

/// Where a piece may go, for the highlight when a drag begins. `promotions`
/// are the destinations that need a piece chosen before the move is made.
fn destinations(request: &Value, board: Board) -> Value {
    let origin = request.text("from");
    let Some(from) = parse_square(&origin) else {
        return refusal(format!("{} is not a square", pystr::repr(&origin)));
    };
    let moves: Vec<Move> = board.legal_moves().into_iter().filter(|mv| mv.from == from).collect();
    let names = |promoting: bool| {
        let mut names: Vec<String> = moves
            .iter()
            .filter(|mv| !promoting || mv.promotion.is_some())
            .map(|mv| square_name(mv.to))
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    };
    json!({"from": origin, "destinations": names(false), "promotions": names(true)})
}

/// Plays a move and reports what it was. An illegal one is a normal answer:
/// the widget asks on every drop.
fn apply_move(request: &Value, mut board: Board) -> Value {
    let uci = request.some_text("uci").unwrap_or_else(|| {
        ["from", "to", "promotion"].iter().map(|key| request.text(key)).collect()
    });
    let Ok(mv) = Move::from_uci(&uci) else {
        let reason = format!("{} is not a move", pystr::repr(&uci));
        return json!({"legal": false, "reason": reason});
    };
    if !mv.is_null() && needs_promotion(&board, mv) {
        // Not illegal but incomplete: the widget puts up the piece chooser.
        return json!({
            "legal": false,
            "needs_promotion": true,
            "from": square_name(mv.from),
            "to": square_name(mv.to),
            "choices": ["q", "r", "b", "n"],
        });
    }
    let san = match board.san(mv) {
        Ok(san) if !mv.is_null() && board.is_legal(mv) => san,
        _ => return json!({"legal": false, "reason": "not a legal move in this position"}),
    };
    if let Err(error) = board.push(mv) {
        return json!({"legal": false, "reason": error.message});
    }
    json!({
        "legal": true,
        "san": san,
        "uci": mv.uci(),
        "fen": board.fen(),
        "check": board.is_check(),
        "checkmate": board.is_checkmate(),
        "stalemate": board.is_stalemate(),
        "game_over": board.is_game_over(),
    })
}

/// A pawn that would reach the last rank, with no piece named.
fn needs_promotion(board: &Board, mv: Move) -> bool {
    mv.promotion.is_none()
        && board.piece_at(mv.from).is_some_and(|piece| {
            let last = if piece.color.is_white() { 7 } else { 0 };
            piece.kind == PieceType::Pawn && rank_of(mv.to) == last
        })
        && board.legal_moves().iter().any(|legal| legal.from == mv.from && legal.to == mv.to)
}

/// Judges a position being assembled by hand. Most states on the way there are
/// illegal, so problems are reported as issues and never refused.
fn setup_position(request: &Value) -> Value {
    let pieces = request.entries("pieces");
    let symbol = |sq: Square| pieces.get(&square_name(sq)).filter(|symbol| truthy(symbol));
    let mut ranks = Vec::with_capacity(8);
    for rank in (0..8).rev() {
        let mut row = String::new();
        let mut empty = 0;
        for file in 0..8 {
            let Some(symbol) = symbol(square(file, rank)) else {
                empty += 1;
                continue;
            };
            if empty > 0 {
                row += &empty.to_string();
                empty = 0;
            }
            row += &json::text_of(symbol);
        }
        if empty > 0 {
            row += &empty.to_string();
        }
        ranks.push(row);
    }
    let turn = Some(request.text("turn")).filter(|turn| turn == "b").unwrap_or_else(|| "w".into());
    let fen = format!(
        "{} {turn} {} {} {} {}",
        ranks.join("/"),
        request.text_or("castling", "-"),
        request.text_or("en_passant", "-"),
        request.integer("halfmove", 0).max(0),
        request.integer("fullmove", 1).max(1),
    );
    let report = fen::validate_fen(&fen, None).to_value();
    json!({"fen": fen, "report": report})
}

fn translate_notation(request: &Value) -> Value {
    let tokens = request.texts("tokens");
    let source =
        request.some_text("source").unwrap_or_else(|| san::detect_language(&tokens).to_string());
    let language = request.text_or("target", "en");
    let castling = request.text_or("castling", "O-O");
    let target = san::Target {
        language: &language,
        figurine: request.flag("figurine"),
        castling: &castling,
    };
    let translated: Vec<String> =
        tokens.iter().map(|token| san::translate_san(token, &source, target)).collect();
    json!({"source": source, "target": language, "tokens": translated})
}

/// `bytes_base64` carries a file as it was on disk, so that its encoding can be
/// detected; `text` is for PGN that is already Unicode. `headers_only` leaves
/// the moves out, for a table of ten thousand games. `selected` keeps only the
/// games at those indexes; `found` is how many there were.
fn parse_pgn(request: &Value) -> Result<Value> {
    let path = request.text("path");
    let mut report = match request.some_text("bytes_base64") {
        Some(data) => pgn::read_pgn_bytes(&base64::decode(&data)?, &path),
        None => pgn::parse_pgn_text(&request.text("text"), &path),
    };
    let found = report.games.len();
    let selected = request.integers("selected");
    if !selected.is_empty() {
        let game = |&index: &i64| report.games.get(usize::try_from(index).ok()?).cloned();
        report.games = selected.iter().filter_map(game).collect();
    }
    let mut report = report.to_value();
    if request.flag("headers_only")
        && let Some(games) = report["games"].as_array_mut()
    {
        for game in games.iter_mut().filter_map(Value::as_object_mut) {
            let moves = game.shift_remove("moves");
            let count = moves.as_ref().and_then(Value::as_array).map_or(0, Vec::len);
            game.insert("ply_count".into(), count.into());
        }
    }
    Ok(json!({"report": report, "found": found}))
}

/// Opening, ending and themes at once, as the game properties show them.
fn classify_game(request: &Value) -> Value {
    let game = Game::from_value(request.field("game"));
    let tags = themes::collect_themes(&game, request.flag_or("derive_themes", true));
    json!({
        "eco": eco::classify_game(&game, true).to_value(),
        "endgame": endgame::classify_endgame(&game).to_value(),
        "themes": tags.iter().map(themes::ThemeTag::to_value).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::answer;

    #[test]
    fn chosen_games_come_in_the_order_asked_for() {
        let text =
            "[White \"A\"]\n\n1. e4 *\n\n[White \"B\"]\n\n1. d4 *\n\n[White \"C\"]\n\n1. c4 *\n";
        let whites = |selected: Value| {
            let reply = answer("parse_pgn", &json!({"text": text, "selected": selected}));
            assert_eq!(reply["found"], 3);
            let games = reply["report"].list("games").to_vec();
            games.iter().map(|game| game["headers"].text("White")).collect::<Vec<_>>()
        };
        assert_eq!(whites(Value::Null), ["A", "B", "C"]);
        assert_eq!(whites(json!([])), ["A", "B", "C"]);
        assert_eq!(whites(json!([2, 0, 9, -1])), ["C", "A"]);
        assert!(whites(json!([9])).is_empty());
    }

    #[test]
    fn the_caret_names_the_move_it_follows() {
        let label = |text: &str| {
            let request = json!({"text": text, "offset": text.len()});
            answer("caret_position", &request)["label"].clone()
        };
        assert_eq!(label("1. e4 e5 2. Nf3"), "2. Nf3");
        assert_eq!(label("1. e4 e5"), "1... e5");
        assert_eq!(label(""), Value::Null);
    }
}
