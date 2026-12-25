//! The `core.*` calls.

use super::{caret, eco, edit, endgame, fen, game::Game, nag, pgn, players, san, themes};
use crate::api::bytes_arg;
use crate::error::Result;
use crate::json::{Get, Value, json};

fn chess960(args: &Value) -> Option<bool> {
    args.field("chess960").as_bool()
}

/// Runs a call; `None` when this area has no such function.
pub fn call(function: &str, args: &Value) -> Option<Result<Value>> {
    let text = || args.text("text");
    Some(Ok(match function {
        // -- fen
        "parse_fen" => fen::parse_fen(&text(), chess960(args)).to_value(),
        "validate_fen" => fen::validate_fen(&text(), chess960(args)).to_value(),
        "placement_of" => return Some(fen::placement_of(&text()).map(Value::from)),
        "infer_castling" => json!(fen::infer_castling_from_placement(&args.text("placement"))),
        "fen_from_placement" => {
            let turn = args.text_or("turn", "w");
            let en_passant = args.text_or("en_passant", "-");
            let fields = fen::Fields {
                turn: &turn,
                castling: args.field("castling").as_str(),
                en_passant: &en_passant,
                halfmove: args.integer("halfmove", 0),
                fullmove: args.integer("fullmove", 1),
            };
            let full = fen::fen_from_placement(&args.text("placement"), fields);
            return Some(full.map(Value::from));
        }
        "parse_epd" => {
            let record = fen::parse_epd(&text());
            json!({
                "record": record.to_value(),
                "turn": record.turn.to_string(),
                "castling": record.castling,
                "en_passant": record.en_passant,
            })
        }

        // -- nag
        "known_nags" => nag::known_nags().map(nag::Nag::to_value).collect(),
        "format_nags" => {
            let style = nag::Style::from_name(&args.text("style"));
            json!(nag::format_nags(&args.integers("codes"), style))
        }
        "nags_from_suffix" => json!(nag::nags_from_suffix(&text())),
        "split_suffix" => {
            let san = text();
            let (body, nags) = nag::split_suffix(&san);
            json!([body, nags])
        }

        // -- san
        "piece_letters" => san::PIECE_LETTERS
            .iter()
            .map(|(code, letters)| (code.to_string(), keyed(letters)))
            .collect(),
        "figurines" => keyed(&san::FIGURINES),
        "figurine_letters" => san::figurine_letters(&args.text("language"))
            .into_iter()
            .map(|(letter, piece)| (letter.to_string(), json!(piece)))
            .collect(),
        "parse_san" => {
            let token = san::parse_san(&text(), &args.text("language"));
            json!({
                "piece": token.piece.map(String::from).unwrap_or_default(),
                "body": token.body,
                "check": token.check,
                "nags": token.nags,
                "castling": token.castling,
                "promotion": token.promotion.map(String::from).unwrap_or_default(),
                "is_null": token.is_null,
            })
        }
        "translate_san" => {
            let language = args.text("target");
            let castling = args.text_or("castling", "O-O");
            let target = san::Target {
                language: &language,
                figurine: args.flag("figurine"),
                castling: &castling,
            };
            json!(san::translate_san(&text(), &args.text("source"), target))
        }
        "render_san" => {
            let token = args.field("token");
            let token = san::SanToken {
                piece: token.text("piece").chars().next(),
                body: token.text("body"),
                check: token.text("check"),
                nags: token.integers("nags"),
                castling: token.text("castling"),
                promotion: token.text("promotion").chars().next(),
                is_null: token.flag("is_null"),
            };
            json!(token.render(&args.text("language"), args.flag("figurine")))
        }
        "detect_language" => json!(san::detect_language(&args.texts("tokens"))),

        // -- pgn
        "parse_pgn_text" => pgn::parse_pgn_text(&text(), &args.text("path")).to_value(),
        "read_games" => {
            let mut issues = Vec::new();
            let games = pgn::read_games(&text(), &args.text("path"), &mut issues);
            let games: Vec<Value> = games.iter().map(Game::to_value).collect();
            let issues: Vec<Value> = issues.iter().map(pgn::ParseIssue::to_value).collect();
            json!({"games": games, "issues": issues})
        }
        "read_pgn_bytes" => {
            let data = match bytes_arg(args, "data") {
                Ok(data) => data,
                Err(error) => return Some(Err(error)),
            };
            pgn::read_pgn_bytes(&data, &args.text("path")).to_value()
        }
        "detect_encoding" => match bytes_arg(args, "data") {
            Ok(data) => json!(super::encoding::detect(&data).name()),
            Err(error) => return Some(Err(error)),
        },
        "game_to_pgn" => {
            let wrap = args.integer("wrap", 80).max(0) as usize;
            json!(pgn::game_to_pgn(&Game::from_value(args.field("game")), wrap))
        }
        "find_unparsed_tokens" => json!(pgn::find_unparsed_tokens(&text())),
        "clean_comment" => json!(pgn::clean_comment(&text())),
        "decode_caret_codes" => json!(pgn::decode_caret_codes(&text())),

        // -- caret and editing
        "resolve_caret" => caret::resolve_caret(&text(), args.integer("offset", 0)).to_value(),
        "edit" => return Some(edit_game(args)),

        // -- classification
        "eco_lines" => json!(eco::ECO_LINES.as_slice()),
        "lookup_position" => match crate::board::Board::from_fen(&args.text("fen")) {
            Ok(board) => eco::lookup_position(&board).unwrap_or_default().to_value(),
            Err(error) => return Some(Err(error)),
        },
        "classify_moves" => {
            eco::classify_moves(args.texts("moves").iter().map(String::as_str)).to_value()
        }
        "classify_game" => {
            let game = Game::from_value(args.field("game"));
            eco::classify_game(&game, args.flag_or("prefer_header", true)).to_value()
        }
        "eco_letter_name" => json!(eco::eco_letter_name(&text())),
        "endgame_families" => {
            endgame::FAMILY_NAMES.iter().map(|(id, name)| (id.to_string(), json!(name))).collect()
        }
        "material_from_fen" => {
            let (white, black) = endgame::material_from_fen(&args.text("fen"));
            json!([white.to_value(), black.to_value()])
        }
        "classify_endgame" => {
            endgame::classify_endgame(&Game::from_value(args.field("game"))).to_value()
        }
        "themes" => json!(themes::THEMES.as_slice()),
        "theme_name" => json!(themes::theme_name(&text())),
        "normalize_theme" => json!(themes::normalize(&text())),
        "collect_themes" => {
            let game = Game::from_value(args.field("game"));
            let tags = themes::collect_themes(&game, args.flag_or("derive", true));
            tags.iter().map(themes::ThemeTag::to_value).collect()
        }

        // -- players
        "normalise_name" => players::normalise_name(&text()).to_value(),
        "player_key" => json!(name_arg(args.field("name")).key()),
        "player_sort_key" => json!(players::sort_key(&name_arg(args.field("name")))),
        "players_compatible" => {
            json!(name_arg(args.field("name")).is_compatible_with(&name_arg(args.field("other"))))
        }
        "registry" => registry(args),
        _ => return None,
    }))
}

fn name_arg(data: &Value) -> players::PlayerName {
    players::PlayerName {
        surname: data.text("surname"),
        forenames: data.texts("forenames"),
        raw: data.text("raw"),
    }
}

/// Replays the spellings `added` so far, then answers for one, or for all.
fn registry(args: &Value) -> Value {
    let aliases = args.entries("aliases");
    let mut registry =
        players::PlayerRegistry::new(aliases.iter().map(|(canonical, spellings)| {
            let spellings = spellings.as_array().map_or(&[][..], Vec::as_slice);
            (canonical.as_str(), spellings.iter().map(crate::json::text_of).collect())
        }));
    for raw in args.texts("added") {
        registry.add(&raw);
    }
    match args.field("raw").as_str() {
        Some(raw) => json!(registry.canonical(raw).map(|name| name.to_value())),
        None => registry.all_names().iter().map(players::PlayerName::to_value).collect(),
    }
}

/// Runs one edit. The reply carries the edited game and the cursor's path.
pub fn edit_game(args: &Value) -> Result<Value> {
    let mut game = Game::from_value(args.field("game"));
    let path = args.integers("path");
    let operation = args.text("operation");
    let edit = match operation.as_str() {
        "promote" => edit::promote_variation(&mut game, &path),
        "demote" => edit::demote_to_variation(&mut game, &path),
        "delete_variation" => edit::delete_variation(&mut game, &path),
        "delete_from" => edit::delete_from(&mut game, &path),
        "comment" => edit::set_comment(&mut game, &path, &args.text("text"), args.flag("before")),
        "nags" => edit::set_nags(&mut game, &path, &args.integers("nags")),
        _ => {
            return Err(crate::error::Error::value(format!(
                "unknown operation {}",
                crate::pystr::repr(&operation)
            )));
        }
    };
    Ok(edit::to_value(&game, &path, edit))
}

fn keyed(letters: &san::Letters) -> Value {
    san::PIECES
        .iter()
        .zip(letters)
        .map(|(piece, letter)| (piece.to_string(), json!(letter)))
        .collect()
}
