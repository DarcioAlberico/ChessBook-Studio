//! The `translate.*` calls.

use super::attempts::{self, Failure, Next, Spent};
use super::document::{Document, Rendering, markup_problem};
use super::glossary::{self, Kind, Rule, rules_from};
use super::markup::Tree;
use super::run::{self, Host, Options, Outcome};
use super::service::{self, Cooldown, Pacer, Request, Service};
use super::{comment, glossary_file, language, notation, protect, qa, sentinel};
use crate::api::bytes_value;
use crate::core::game::Game;
use crate::error::Error;
use crate::json::{Get, Value, json};

/// Runs a translation of `texts` or of documents' `units`, whichever is given.
/// Not one of the calls below: the service it talks to is an object.
pub fn translate<H: Host>(args: &Value, host: &mut H) -> Result<Outcome, H::Error> {
    let options = Options {
        glossary: rules_from(args.list("glossary")),
        source: args.text("source"),
        target: args.text("target"),
        max_batch_chars: args.integer("max_batch_chars", 0).max(0) as usize,
        max_consecutive_failures: args.integer("max_consecutive_failures", 0).max(0) as usize,
    };
    if args.field("units").is_null() {
        return run::translate_comments(&args.texts("texts"), &options, host);
    }
    let units = args.list("units").iter();
    let units = units.map(|unit| (unit.text("protected"), unit.texts("kinds"))).collect();
    run::translate_units(units, &options, host)
}

/// Runs a call; `None` when this area has no such function.
pub fn call(function: &str, args: &Value) -> Option<Result<Value, Error>> {
    let text = || args.text("text");
    let (source, target) = (args.text("source"), args.text("target"));
    let rules = || rules_from(args.list("rules"));
    let size = |key: &str| args.integer(key, 0).max(0) as usize;
    Some(Ok(match function {
        // -- glossary
        "seed_rules" => glossary::seed_rules().map(|rule| rule.to_value()).collect(),
        "parse_glossary" => {
            let rules = glossary_file::parse(&text(), &args.text("default_scope"));
            return Some(rules.map(|rules| values(&rules)));
        }
        "load_glossary" => {
            let rules = glossary_file::load(&args.text("path"), &args.text("default_scope"));
            return Some(rules.map(|rules| values(&rules)));
        }
        "format_rules" => json!(glossary::format_rules(&rules(), &args.text("default_scope"))),
        "scope_matches" => json!(glossary::scope_matches(&args.text("scope"), &source, &target)),
        "expand_squares" => values(&Rule::from_value(args.field("rule")).expand_squares()),
        "seeds_kept" => json!(glossary::seeds_kept(&rules(), &rules_from(args.list("seed")))),
        "rules_for" => {
            let kind = Kind::from_name(&args.text("kind"));
            values(&glossary::rules_for(rules(), kind, &source, &target))
        }
        "find_matches" => glossary::find_matches(&text(), &args.text("pattern"))
            .into_iter()
            .map(|found| json!([found.start, found.end]))
            .collect(),
        "match_case" => {
            json!(glossary::match_case(&args.text("matched"), &args.text("replacement")))
        }
        "order_rules" => json!(glossary::order_rules(&rules())),
        "apply_rules" => json!(glossary::apply_rules(&text(), &rules())),
        "untranslated_terms" => json!(glossary::untranslated_terms(&text(), &rules())),

        // -- quality
        "eval_symbol_names" => json!(qa::EVAL_SYMBOLS),
        "eval_symbols" => json!(qa::eval_symbols(&text())),
        "suspect_term_table" => json!(qa::SUSPECT_TERMS),
        "suspect_terms" => {
            json!(qa::suspect_terms(&args.text("original"), &text(), &source, &target))
        }
        "quality_warnings" => {
            let original = args.text("original");
            json!(qa::quality_warnings(&original, &text(), &source, &target, &rules()))
        }

        // -- comments
        "protect_chess_text" => json!(comment::protect_chess_text(&text())),
        "sentinel_problem" => json!(sentinel::problem(&text(), size("expected"))),
        "sentinels_intact" => json!(sentinel::intact(&text(), size("expected"))),
        "substitute_sentinels" => {
            let restored = sentinel::restore(&text(), &args.texts("values"), str::to_string);
            return Some(restored.map(Value::from));
        }
        "collapse" => json!(comment::collapse(&text())),
        "split_long_text" => json!(comment::split_long_text(&text(), size("max_chars"))),
        "batch_groups" => {
            let sizes: Vec<usize> =
                args.integers("sizes").into_iter().map(|size| size.max(0) as usize).collect();
            json!(comment::batch_groups(&sizes, size("max_chars")))
        }
        "split_batch" => json!(comment::split_batch(&text(), size("expected"))),

        // -- headers
        "encode_header" => json!(protect::encode_header(&text())),
        "decode_header" => json!(protect::decode_header(&text())),
        "protect_game" => protect::protect_game(&game(args)).to_value(),
        "restore_game" => protect::restore_game(&game(args)).to_value(),
        "encode_snapshot" => json!(protect::encode_snapshot(&game(args))),
        "decode_snapshot" => json!(protect::decode_snapshot(&text())),
        "snapshot_svg" => json!(protect::snapshot_svg(&game(args))),
        "extract_snapshots" => json!(protect::extract_snapshots(&text())),

        // -- documents
        "parse_xhtml" => Tree::parse(&text()).to_value(),
        "chess_token_source" => json!(notation::chess_token_source(&args.text("language"))),
        "convert_notation" => json!(notation::convert_notation(&text(), &source, &target)),
        "has_prose" => json!(notation::has_prose(&text())),
        "in_source_script" => json!(notation::in_source_script(&text(), &source)),
        "units" => {
            let text = text();
            let document = Document::new(&text, &args.text("language"));
            let units = document.units.iter().map(|unit| {
                let kinds: Vec<&str> = unit.tokens.iter().map(|token| token.kind()).collect();
                json!({"protected": unit.protected, "kinds": kinds})
            });
            units.collect()
        }
        "render" => {
            let text = text();
            let translated: Vec<Option<String>> = args
                .list("translated")
                .iter()
                .map(|answer| answer.as_str().map(String::from))
                .collect();
            let rendering = Rendering {
                source: &source,
                target: &target,
                convert: args.flag("convert"),
                set_language: args.flag("set_language"),
            };
            let document = Document::new(&text, &args.text("language"));
            return Some(document.render(&translated, rendering).map(Value::from));
        }
        "script_language" => json!(language::from_script(&args.texts("texts"))),
        "declared_language" => json!(language::declared(&text())),
        "declare_language" => json!(language::declare(&text(), &args.text("language"))),
        "markup_problem" => {
            let kinds = args.texts("kinds");
            let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
            json!(markup_problem(&text(), &kinds))
        }

        // -- services
        "service_limits" => json!({
            "base_delay": service::BASE_DELAY,
            "pace_first_multiplier": service::PACE_FIRST_MULTIPLIER,
            "pace_growth": service::PACE_GROWTH,
            "pace_max_multiplier": service::PACE_MAX_MULTIPLIER,
            "pace_decay": service::PACE_DECAY,
            "pace_clean_streak": service::PACE_CLEAN_STREAK,
            "retry_base_seconds": service::RETRY_BASE_SECONDS,
            "retry_base_429_seconds": service::RETRY_BASE_429_SECONDS,
            "retry_max_seconds": service::RETRY_MAX_SECONDS,
            "cooldown_budget_seconds": service::COOLDOWN_BUDGET_SECONDS,
        }),
        "pace" => pace(args),
        "retry_delay" => {
            json!(service::retry_delay(args.integer("attempt", 1), args.field("status").as_i64()))
        }
        "cooldown" => {
            let cooldown = if args.flag("keyed") { Cooldown::KEYED } else { Cooldown::FREE };
            let (count, used) = (args.integer("count", 1), args.number("used", 0.0));
            json!(cooldown.wait(count, used, &args.text("retry_after")))
        }
        "after_failure" => after_failure(args),
        "language_names" => service::LANGUAGE_NAMES
            .iter()
            .map(|(code, name)| (code.to_string(), json!(name)))
            .collect(),
        "language_name" => json!(service::language_name(&text())),
        "glossary_hint" => json!(service::glossary_hint(&target, size("limit"))),
        "system_prompt" => json!(service::system_prompt(&source, &target)),
        "to_model_placeholders" => json!(service::to_model_placeholders(&text())),
        "from_model_placeholders" => json!(service::from_model_placeholders(&text())),
        "deepl_url" => json!(service::deepl_url(&args.text("key"))),
        "deepl_language" => json!(service::deepl_language(&text(), args.flag("is_target"))),
        "request" => {
            let service = Service::from_name(&args.text("service"));
            request(service.request(&text(), &source, &target, &args.text("key")))
        }
        "chat_request" => request(service::chat_request(
            &args.text("url"),
            &args.text("model"),
            &args.text("system"),
            &text(),
            args.integer("attempt", 1),
        )),
        "read_answer" => {
            let payload = args.field("payload");
            let answer = match args.text("service").as_str() {
                "ollama" => service::read_chat(payload),
                name => Service::from_name(name).read(payload.clone()),
            };
            return Some(answer.map(Value::from));
        }
        "default_config" => service::default_config(),
        "merge_config" => service::merge_config(args.field("loaded")),
        "available_providers" => {
            json!(service::available_providers(args.field("config"), &args.texts("models")))
        }
        "qa_report" => json!(service::qa_report(
            args.field("report"),
            args.field("translations"),
            &source,
            &target,
            &args.text("unit_name"),
        )),
        _ => return None,
    }))
}

fn values(rules: &[Rule]) -> Value {
    rules.iter().map(Rule::to_value).collect()
}

fn game(args: &Value) -> Game {
    Game::from_value(args.field("game"))
}

fn request(request: Request) -> Value {
    let headers: Value =
        request.headers.into_iter().map(|(name, value)| (name.to_string(), json!(value))).collect();
    json!({"url": request.url, "headers": headers, "data": bytes_value(&request.body)})
}

/// The pacer's state after one more answer.
fn pace(args: &Value) -> Value {
    let mut pacer = Pacer {
        multiplier: args.number("multiplier", 1.0),
        clean_run: args.integer("clean_run", 0),
        rate_limited: args.integer("rate_limited", 0),
    };
    if args.flag("refused") {
        pacer.record_rate_limited();
    } else {
        pacer.record_success();
    }
    json!({
        "multiplier": pacer.multiplier,
        "clean_run": pacer.clean_run,
        "rate_limited": pacer.rate_limited,
    })
}

/// What to do about a request without an answer: `error` to give up, else the
/// seconds of a `cooldown`, else a retry.
fn after_failure(args: &Value) -> Value {
    let failure = if !args.field("network").is_null() {
        Failure::Network(args.text("network"))
    } else if let Some(status) = args.field("status").as_i64() {
        Failure::Status(status, args.text("retry_after"))
    } else {
        Failure::Malformed(args.text("malformed"))
    };
    let spent = Spent {
        attempts: args.integer("attempts", 1),
        cooldowns: args.integer("cooldowns", 1),
        rate_limited: args.integer("rate_limited", 1),
        cooldown_used: args.number("cooldown_used", 0.0),
    };
    let service = Service::from_name(&args.text("service"));
    let (log, next) = attempts::after_failure(service, &failure, spent);
    let (error, cooldown) = match next {
        Next::GiveUp(reason) => (Some(reason), None),
        Next::CoolDown(seconds) => (None, Some(seconds)),
        Next::Retry => (None, None),
    };
    json!({"log": log, "error": error, "cooldown": cooldown})
}
