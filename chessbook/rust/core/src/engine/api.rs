//! The `engine.*` calls.

use super::analysis::{self, Assessment, Finding, Plan, Scope, Thresholds};
use super::discovery;
use super::score::Score;
use super::session::{self, Options, Patience, Session};
use super::uci::Limit;
use crate::core::game::Game;
use crate::error::{Error, Result};
use crate::json::{Get, Value, json};

/// Runs a call; `None` when this area has no such function.
pub fn call(function: &str, args: &Value) -> Option<Result<Value>> {
    let options = || Options::from_value(args.field("options"));
    let patience = || Patience::from_value(args);
    let game = || Game::from_value(args.field("game"));
    let plan = || Plan::from_value(args.field("plan"));
    let evaluations = || args.entries("evaluations");
    let thresholds = || Thresholds::from_value(args.field("thresholds"));
    let as_is = std::convert::identity;
    Some(Ok(match function {
        // -- judging
        "win_percent" => json!(analysis::win_percent(args.number("value", 0.0))),
        "score_payload" => {
            let score = match args.field("mate").as_i64() {
                None => Score::Cp(args.integer("cp", 0)),
                Some(0) if args.integer("value", 0) > 0 => Score::MateGiven,
                Some(moves) => Score::Mate(moves),
            };
            score.to_value()
        }
        "plan_game" => analysis::plan_game(&game(), Scope::from_value(args)).to_value(),
        "assess" => {
            let assessments = analysis::assess(&plan(), &evaluations(), thresholds());
            assessments.iter().map(|assessment| Assessment::to_value(assessment, as_is)).collect()
        }
        "review" => {
            let maximum = args.integer("max_diagrams", 8);
            analysis::review(&game(), &plan(), &evaluations(), thresholds(), maximum)
                .to_value(as_is)
        }
        "announced_mates" => {
            analysis::announced_mates(&game()).iter().map(Finding::to_value).collect()
        }

        // -- talking to an engine
        "limit" => Limit::from_value(args.field("limit")).to_value(),
        "shared_session" => json!(session::hold(session::shared(options()))),
        "shared_session_is_open" => json!(session::shared_is_open(&options())),
        "close_shared_session" => {
            session::close_shared();
            Value::Null
        }
        "new_session" => json!(session::hold(Session::new(options()))),
        "release_session" => {
            session::release(args.integer("id", 0).unsigned_abs());
            Value::Null
        }
        "session_state" | "open_session" | "close_session" | "analyse" => {
            let Some(session) = session::held(args.integer("id", 0).unsigned_abs()) else {
                return Some(Err(Error::new("KeyError", "no such engine session")));
            };
            match function {
                "session_state" => session.to_value(),
                "open_session" => json!(session.open(patience())),
                "close_session" => {
                    session.close();
                    Value::Null
                }
                _ => {
                    let limit = Limit::from_value(args.field("limit"));
                    let lines = args.integer("multipv", 1);
                    session.analyse(&args.text("fen"), limit, lines, patience())
                }
            }
        }

        // -- finding one
        "probe" => {
            let candidate = discovery::probe(&args.text("path"), &args.texts("args"), patience());
            candidate.to_value(&args.text_or("source", discovery::ON_PATH))
        }
        "find_engines" => {
            let probe_all = args.flag_or("probe_all", true);
            let found = discovery::find_engines(
                &args.text("path"),
                &args.texts("args"),
                probe_all,
                patience(),
            );
            found.iter().map(|(source, candidate)| candidate.to_value(source)).collect()
        }
        "user_engine_dir" => json!(discovery::user_engine_dir().to_string_lossy()),
        "clear_probe_cache" => {
            discovery::clear_cache();
            Value::Null
        }
        "probe_cache_size" => json!(discovery::cache_size()),
        _ => return None,
    }))
}
