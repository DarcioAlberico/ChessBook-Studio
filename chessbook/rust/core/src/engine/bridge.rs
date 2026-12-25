//! The C++ layer's calls about engines.
//!
//! Analysing a game is the one job in this program that is both slow and
//! open-ended, so it is split: ask what work there is, do one unit of it,
//! repeat, then judge the results. The interface drives that loop, which is
//! what makes the progress bar move and Cancel work.
//!
//! Every call that talks to an engine takes `handshake_timeout` and
//! `reply_timeout`, in seconds, beside what its caller sends.

use super::analysis::{self, Evaluations, Plan, Scope, Thresholds, two_places};
use super::discovery;
use super::session::{self, Options, Patience, Session};
use super::uci::Limit;
use crate::core::desk::numbered;
use crate::core::game::Game;
use crate::error::Result;
use crate::json::{Get, Value, json, text_of, truthy};

pub fn call(name: &str, request: &Value) -> Option<Result<Value>> {
    Some(Ok(match name {
        "engine_status" => status(request),
        // One position is the same question from the evaluation bar and from a
        // run over a game.
        "engine_analyse" | "engine_step" => {
            let options = Options::from_value(request.field("options"));
            let session = session::shared(options);
            let analysis = analyse(&session, &request.text("fen"), request);
            json!({"analysis": analysis, "engine": session.identity()})
        }
        "engine_plan" => {
            let game = Game::from_value(request.field("game"));
            json!({"plan": analysis::plan_game(&game, Scope::from_value(request)).to_value()})
        }
        "engine_review" => {
            let game = Game::from_value(request.field("game"));
            let plan = Plan::from_value(request.field("plan"));
            let review = review(&game, &plan, &request.entries("evaluations"), request);
            let rows: Vec<Value> = review.list("assessments").iter().filter_map(row).collect();
            json!({"review": review, "rows": rows})
        }
        "engine_analyse_game" => analyse_game(request),
        "engine_close" => {
            session::close_shared();
            json!({"closed": true})
        }
        _ => return None,
    }))
}

/// What engines this machine has, and which one would be used. A machine with
/// none is a normal machine, and not an error.
fn status(request: &Value) -> Value {
    if request.flag("rescan") {
        discovery::clear_cache();
    }
    let engines: Vec<Value> = discovery::find_engines(
        &request.text("path"),
        &request.texts("args"),
        request.get("probe_all").is_none_or(truthy),
        Patience { handshake: discovery::HANDSHAKE, ..Patience::from_value(request) },
    )
    .iter()
    .map(|(source, candidate)| candidate.to_value(source))
    .collect();
    let selected = engines.iter().find(|engine| engine.flag("ok"));
    json!({
        "available": selected.is_some(),
        "selected": selected,
        "engines": engines,
        "user_dir": discovery::user_engine_dir().to_string_lossy(),
    })
}

fn analyse(session: &Session, fen: &str, request: &Value) -> Value {
    let options = request.field("options");
    // Asked for with the position, or once for all in the options.
    let lines = match request.field("multipv") {
        Value::Null => options.integer("multipv", 1),
        _ => request.integer("multipv", 1),
    };
    let limit = Limit::from_value(request.field("limit"));
    session.analyse(fen, limit, lines, Patience::from_value(request))
}

fn review(game: &Game, plan: &Plan, evaluations: &Evaluations, request: &Value) -> Value {
    let limits = Thresholds::from_value(request.field("thresholds"));
    let maximum = request.integer("max_diagrams", 8);
    analysis::review(game, plan, evaluations, limits, maximum).to_value(two_places)
}

/// An assessment as a reviewer reads it, or nothing when there is no news in it.
///
/// A row has to earn its place: something to act on, something wrong, or a mate
/// not taken. "Best" is the engine agreeing with the author, which is most of a
/// game worth publishing, and would bury the two rows that matter.
fn row(assessment: &Value) -> Option<Value> {
    let category = assessment.text("category");
    let is_wrong = matches!(category.as_str(), "blunder" | "mistake" | "inaccuracy");
    let missed_mate = assessment.flag("missed_mate");
    if !is_wrong && !missed_mate && assessment.list("suggested_nags").is_empty() {
        return None;
    }
    let loss = assessment.number("loss", 0.0);
    Some(json!({
        "label": numbered(assessment.integer("ply", 0), &assessment.text("san")),
        "category": category,
        "missed_mate": missed_mate,
        // Less than this would print as nothing lost.
        "loss": (loss >= 0.05).then_some(loss),
        "best_san": assessment.field("best_san"),
        "score": assessment.field("score_after").text("text"),
        "nags": assessment.field("suggested_nags"),
        "path": assessment.field("path"),
        // The position the player had to solve.
        "fen": assessment.field("fen_before"),
    }))
}

/// Plans, searches and judges a whole game, for callers with nobody watching a
/// progress bar.
///
/// An engine this call had to start is ended by it. One that was running with
/// the same options belongs to whoever started it.
fn analyse_game(request: &Value) -> Value {
    let game = Game::from_value(request.field("game"));
    let plan = analysis::plan_game(&game, Scope::from_value(request));
    let options = Options::from_value(request.field("options"));
    let borrowed = session::shared_is_open(&options);
    let session = session::shared(options);

    let mut evaluations = Evaluations::new();
    let mut failed = String::new();
    for fen in &plan.positions {
        let analysis = analyse(&session, fen, request);
        let error = (!analysis.flag("ok")).then(|| text_of(analysis.field("error")));
        evaluations.insert(fen.clone(), analysis);
        if let Some(error) = error {
            // One dead engine, not one dead position: stop rather than spend a
            // minute collecting the same failure eighty times.
            failed = error;
            break;
        }
    }
    if !borrowed {
        session::close_shared();
    }
    json!({
        "review": review(&game, &plan, &evaluations, request),
        "engine": session.identity(),
        "analysed": evaluations.len(),
        "planned": plan.positions.len(),
        "engine_error": failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_news_gets_a_row() {
        let assessment = |category: &str, missed_mate: bool, nags: Value| {
            row(&json!({
                "ply": 6, "san": "Nf6", "category": category, "missed_mate": missed_mate,
                "loss": 0.04, "suggested_nags": nags, "score_after": {"text": "+1.20"},
                "fen_before": "before", "path": [5], "best_san": "g6",
            }))
        };
        assert_eq!(assessment("best", false, json!([])), None);
        assert_eq!(assessment("", false, json!([])), None);
        assert!(assessment("best", true, json!([])).is_some());
        assert!(assessment("best", false, json!([14])).is_some());
        let row = assessment("blunder", false, json!([4])).unwrap();
        assert_eq!(row["label"], "3... Nf6");
        assert_eq!(row["loss"], Value::Null);
        assert_eq!(row["score"], "+1.20");
        assert_eq!(row["fen"], "before");
    }
}
