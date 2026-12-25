//! The tools the program, its plugins and the command line share: small
//! operations a person can ask for by name.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use unicase::UniCase;

use crate::api::bytes_value;
use crate::board::STARTING_FEN;
use crate::bridge;
use crate::core::eco::classify_game;
use crate::core::fen::validate_fen;
use crate::core::game::{Game, Move};
use crate::core::pgn::{game_to_pgn, parse_pgn_text};
use crate::core::themes::{ThemeTag, collect_themes};
use crate::error::{Error, Result};
use crate::json::{Get, Map, Value, json};
use crate::layout::book::{BookSpec, build};
use crate::pystr;
use crate::render::fontdiag::{FontDiagramOptions, render_font_diagram};
use crate::render::svg::{RenderOptions, render_svg};
use crate::translate::protect::{protect_game, restore_game};
use crate::vision::services::EXTERNAL_SERVICES;

/// The fields of a tool's reply.
type Fields = Map<String, Value>;

/// How a tool does its work.
#[derive(Clone, Copy)]
enum Work {
    /// On the games of the PGN text it is given.
    Games(fn(Vec<Game>, &Value) -> Result<Fields>),
    /// On its request alone.
    Request(fn(&Value) -> Result<Value>),
    /// As one of the calls of the C++ layer, which stay the authority for what
    /// they do: tools, plugins and the program share one contract.
    Bridge(&'static str),
}

struct Tool {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    description: &'static str,
    work: Work,
}

/// One tool, on one line of the table below.
macro_rules! tool {
    ($id:literal, $name:literal, $category:literal, $description:literal, $work:expr) => {
        Tool { id: $id, name: $name, category: $category, description: $description, work: $work }
    };
}

#[rustfmt::skip]
static TOOLS: [Tool; 25] = [
    tool!("validate-fen", "Validate FEN", "positions", "Validate a chess position.", Work::Request(check_fen)),
    tool!("render-diagram", "Render diagram", "positions", "Render SVG or chess-font board.", Work::Request(render_diagram)),
    tool!("parse-pgn", "Parse PGN", "games", "Read games and structured issues.", Work::Games(all_games)),
    tool!("book-statistics", "Book statistics", "games", "Summarize a PGN collection.", Work::Games(statistics)),
    tool!("generate-exercises", "Generate exercises", "training", "Find annotated candidate positions.", Work::Games(exercise_list)),
    tool!("prepare-translation", "Prepare translation", "translation", "Protect headers and omit diagrams.", Work::Games(prepare_translation)),
    tool!("finalize-translation", "Finalize translation", "translation", "Restore headers and rebuild diagrams.", Work::Games(finalize_translation)),
    tool!("build-book", "Build book", "publishing", "Build an EPUB book from games.", Work::Games(build_book)),
    tool!("translate-notation", "Translate notation", "notation", "Translate SAN between languages.", Work::Bridge("translate_notation")),
    tool!("classify-game", "Classify game", "analysis", "Classify opening, endgame and themes.", Work::Bridge("classify_game")),
    tool!("analyze-position", "Analyze position", "analysis", "Analyze a FEN with a configured engine.", Work::Bridge("engine_analyse")),
    tool!("analyze-game", "Analyze game", "analysis", "Review a complete game with an engine.", Work::Bridge("engine_analyse_game")),
    tool!("validate-book", "Validate book", "quality", "Validate XHTML, moves, diagrams and fonts.", Work::Bridge("validate_book")),
    tool!("recognize-diagram", "Recognize diagram", "ocr", "Read a diagram image into a FEN.", Work::Bridge("read_diagram")),
    tool!("scan-diagrams", "Scan diagrams", "ocr", "Process diagram images in batch.", Work::Bridge("scan_diagrams")),
    tool!("export-book", "Export book", "publishing", "Export an EPUB book to HTML or printable output.", Work::Bridge("export_book")),
    tool!("external-ocr-handoff", "External OCR handoff", "ocr", "List browser handoffs for external OCR services.", Work::Request(external_services)),
    tool!("opening-report", "Opening report", "openings", "Group games by ECO opening.", Work::Games(openings)),
    tool!("theme-report", "Theme report", "training", "Detect tactical and endgame themes.", Work::Games(themes)),
    tool!("player-report", "Player report", "statistics", "Summarize results by player.", Work::Games(players)),
    tool!("duplicate-games", "Duplicate games", "quality", "Find duplicate game records.", Work::Games(duplicates)),
    tool!("export-anki", "Export Anki", "training", "Export exercises as Anki TSV.", Work::Games(export_anki)),
    tool!("export-latex", "Export LaTeX", "publishing", "Export a PGN collection as LaTeX.", Work::Games(export_latex)),
    tool!("export-pgn", "Export PGN", "publishing", "Normalize and export PGN text.", Work::Games(export_pgn)),
    tool!("repertoire-report", "Repertoire report", "openings", "Build a player opening repertoire.", Work::Games(repertoire)),
];

/// The `tools.*` calls; `None` for a function that is not one of them.
pub fn call(function: &str, args: &Value) -> Option<Result<Value>> {
    match function {
        "catalog" => Some(Ok(catalog())),
        "run" => Some(run(&args.text("id"), args.field("payload"))),
        _ => None,
    }
}

/// The C++ layer's call about tools.
pub fn bridge_call(name: &str, _request: &Value) -> Option<Result<Value>> {
    (name == "tools").then(|| Ok(json!({"tools": catalog()})))
}

pub fn catalog() -> Value {
    TOOLS
        .iter()
        .map(|tool| {
            json!({
                "id": tool.id,
                "name": tool.name,
                "category": tool.category,
                "description": tool.description,
            })
        })
        .collect()
}

pub fn run(id: &str, request: &Value) -> Result<Value> {
    let tool = TOOLS
        .iter()
        .find(|tool| tool.id == id)
        .ok_or_else(|| Error::value(format!("unknown tool {}", pystr::repr(id))))?;
    match tool.work {
        Work::Games(work) => {
            let report = parse_pgn_text(&request.text("text"), "");
            let issues: Vec<Value> = report.issues.iter().map(|issue| issue.to_value()).collect();
            let mut reply = Map::from_iter([("issues".to_string(), json!(issues))]);
            reply.extend(work(report.games, request)?);
            Ok(reply.into())
        }
        Work::Request(work) => work(request),
        Work::Bridge(name) => Ok(bridge::answer(name, request)),
    }
}

/// A reply with one field.
fn only(name: &str, value: impl Into<Value>) -> Result<Fields> {
    Ok(Map::from_iter([(name.to_string(), value.into())]))
}

/// Games with the numbers people know them by.
fn numbered(games: &[Game]) -> impl Iterator<Item = (usize, &Game)> {
    games.iter().enumerate().map(|(index, game)| (index + 1, game))
}

/// The players' names, without the marks PGN puts for an unknown one.
fn named_players(game: &Game) -> [Option<&str>; 2] {
    ["White", "Black"].map(|tag| Some(game.header(tag)).filter(|n| !["", "?", "-"].contains(n)))
}

fn check_fen(request: &Value) -> Result<Value> {
    Ok(json!({"report": validate_fen(&request.text("fen"), None).to_value()}))
}

fn render_diagram(request: &Value) -> Result<Value> {
    let fen = request.text("fen");
    if request.text_or("mode", "svg") == "svg" {
        let options = request.field("options");
        for name in options.as_object().into_iter().flat_map(Map::keys) {
            if !RenderOptions::FIELDS.contains(&name.as_str()) {
                let name = pystr::repr(name);
                return Err(Error::new("TypeError", format!("unknown diagram option {name}")));
            }
        }
        return Ok(render_svg(&fen, &RenderOptions::from_value(options))?.to_value());
    }
    let profile = request.text_or("profile", "chessmerida");
    let options = FontDiagramOptions { profile, ..FontDiagramOptions::default() };
    Ok(render_font_diagram(&fen, &options)?.to_value())
}

fn external_services(_request: &Value) -> Result<Value> {
    let services: Vec<Value> = EXTERNAL_SERVICES.iter().map(|service| service.to_value()).collect();
    Ok(json!({"services": services}))
}

fn all_games(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    only("games", games.iter().map(Game::to_value).collect::<Value>())
}

fn statistics(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    let mut results: BTreeMap<&str, usize> = BTreeMap::new();
    let mut players: IndexMap<&str, usize> = IndexMap::new();
    let mut diagrams = 0;
    for game in &games {
        *results.entry(&game.result).or_default() += 1;
        for name in named_players(game).into_iter().flatten() {
            *players.entry(name).or_default() += 1;
        }
        diagrams += game.walk().iter().filter(|(mv, _)| mv.diagram.is_some()).count();
    }
    players.sort_by(|_, a, _, b| b.cmp(a));
    let statistics = json!({
        "games": games.len(),
        "plies": games.iter().map(|game| game.moves.len()).sum::<usize>(),
        "results": results,
        "players": players,
        "fen_games": games.iter().filter(|game| game.start_fen.is_some()).count(),
        "requested_diagrams": diagrams,
    });
    only("statistics", statistics)
}

/// A position where somebody marked the move that was played as dubious or
/// worse.
struct Exercise<'a> {
    game: usize,
    mv: &'a Move,
    fen: &'a str,
    is_blunder: bool,
}

const BLUNDERS: [i64; 2] = [2, 4];
const DUBIOUS: i64 = 6;

fn exercises(games: &[Game]) -> Vec<Exercise<'_>> {
    fn visit<'a>(game: usize, line: &'a [Move], start: &'a str, out: &mut Vec<Exercise<'a>>) {
        let mut fen = start;
        for mv in line {
            let is_blunder = mv.nags.iter().any(|nag| BLUNDERS.contains(nag));
            if is_blunder || mv.nags.contains(&DUBIOUS) {
                out.push(Exercise { game, mv, fen, is_blunder });
            }
            for variation in &mv.variations {
                visit(game, variation, fen, out);
            }
            fen = &mv.fen_after;
        }
    }
    let mut out = Vec::new();
    for (number, game) in numbered(games) {
        let start = game.start_fen.as_deref().filter(|fen| !fen.is_empty());
        visit(number, &game.moves, start.unwrap_or(STARTING_FEN), &mut out);
    }
    out
}

fn exercise_list(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    let exercises: Value = exercises(&games)
        .iter()
        .map(|exercise| {
            json!({
                "game": exercise.game,
                "ply": exercise.mv.ply,
                "fen_before": exercise.fen,
                "move": exercise.mv.san,
                "nags": exercise.mv.nags,
                "kind": if exercise.is_blunder { "blunder" } else { "mistake" },
            })
        })
        .collect();
    only("exercises", exercises)
}

fn export_anki(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    let rows: Vec<String> = exercises(&games)
        .iter()
        .map(|Exercise { game, mv, fen, .. }| {
            format!("{fen}\t{}\tGame {game} ply {}", mv.san, mv.ply)
        })
        .collect();
    only("tsv", rows.join("\n"))
}

fn finished_book(mut games: Vec<Game>, spec: &BookSpec) -> Result<Fields> {
    let book = build(&mut games, spec, None)?;
    let files = book.files.iter().map(|(name, data)| (name.clone(), bytes_value(data)));
    let mut reply = only("files", files.collect::<Map<_, _>>())?;
    reply.insert("diagram_count".into(), json!(book.diagram_count));
    Ok(reply)
}

fn build_book(games: Vec<Game>, request: &Value) -> Result<Fields> {
    finished_book(games, &BookSpec::from_project(request.field("spec"))?)
}

fn prepare_translation(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    let spec = BookSpec { translation_mode: true, indexes: Vec::new(), ..BookSpec::default() };
    finished_book(games.iter().map(protect_game).collect(), &spec)
}

fn finalize_translation(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    let spec = BookSpec { diagram_mode: "font".into(), indexes: Vec::new(), ..BookSpec::default() };
    finished_book(games.iter().map(restore_game).collect(), &spec)
}

fn opening(game: &Game) -> Value {
    let opening = classify_game(game, true);
    json!({
        "eco": opening.code,
        "name": opening.name,
        "white": game.header("White"),
        "black": game.header("Black"),
    })
}

fn openings(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    only("openings", games.iter().map(opening).collect::<Value>())
}

/// The openings of one player's games, or of everybody's.
fn repertoire(games: Vec<Game>, request: &Value) -> Result<Fields> {
    let fold = |name: &str| UniCase::new(name).to_folded_case();
    let player = fold(&request.text("player"));
    let is_theirs = |game: &&Game| {
        ["White", "Black"].iter().any(|tag| fold(game.header(tag)).contains(&player))
    };
    let openings: Value = games.iter().filter(is_theirs).map(opening).collect();
    let mut reply = only("player", player.clone())?;
    reply.insert("repertoire".into(), openings);
    Ok(reply)
}

fn themes(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    let rows: Value = numbered(&games)
        .map(|(number, game)| {
            let themes: Value = collect_themes(game, true).iter().map(ThemeTag::to_value).collect();
            json!({"game": number, "themes": themes})
        })
        .collect();
    only("themes", rows)
}

fn players(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    let mut rows = Map::new();
    for game in &games {
        // What the result is to each side. An unfinished game is neither's.
        let outcomes = match game.result.as_str() {
            "1-0" => [Some("wins"), Some("losses")],
            "0-1" => [Some("losses"), Some("wins")],
            "1/2-1/2" => [Some("draws"), Some("draws")],
            _ => [None, None],
        };
        for (name, outcome) in named_players(game).into_iter().zip(outcomes) {
            let Some(name) = name else { continue };
            let row = rows
                .entry(name)
                .or_insert_with(|| json!({"games": 0, "wins": 0, "draws": 0, "losses": 0}));
            for column in ["games"].into_iter().chain(outcome) {
                row[column] = json!(row.integer(column, 0) + 1);
            }
        }
    }
    only("players", rows)
}

/// Games that read the same, move for move and header for header.
fn duplicates(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    let mut seen: IndexMap<String, usize> = IndexMap::new();
    let mut duplicates = Vec::new();
    for (number, game) in numbered(&games) {
        let first = *seen.entry(game_to_pgn(game, 80)).or_insert(number);
        if first != number {
            duplicates.push(json!({"game": number, "same_as": first}));
        }
    }
    only("duplicates", duplicates)
}

fn export_pgn(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    let games: Vec<String> = games.iter().map(|game| game_to_pgn(game, 80)).collect();
    only("pgn", games.join("\n"))
}

fn export_latex(games: Vec<Game>, _request: &Value) -> Result<Fields> {
    let mut lines = vec![r"\documentclass{article}".to_string(), r"\begin{document}".into()];
    for (number, game) in numbered(&games) {
        let (white, black) = (latex(game.header("White")), latex(game.header("Black")));
        let moves: Vec<&str> = game.moves.iter().map(|mv| mv.san.as_str()).collect();
        lines.push(format!(r"\section*{{Game {number}}}"));
        lines.push(format!(r"\textbf{{{white} -- {black}}}\par"));
        lines.push(latex(&moves.join(" ")));
    }
    lines.extend([r"\end{document}".into(), String::new()]);
    only("latex", lines.join("\n"))
}

fn latex(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out += r"\textbackslash{}",
            '~' => out += r"\textasciitilde{}",
            '^' => out += r"\textasciicircum{}",
            '&' | '%' | '#' | '_' | '{' | '}' | '$' => out.extend(['\\', c]),
            c => out.push(c),
        }
    }
    out
}
