//! The calls of the program, the plugins and the scripts: JSON in, JSON out.
//!
//! No call ever fails. A problem comes back as `{"ok": false, "error": ...}`,
//! and every reply carries `schema`, so that a stale core and a new program
//! notice each other instead of misreading fields.

use std::panic::{AssertUnwindSafe, catch_unwind};

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::json::{self, Map, Value, json};

/// Version of the shapes these calls take and return.
pub const SCHEMA: i64 = 1;

/// Variations nest, and a request nests three levels for each of them.
const MAX_NESTING: usize = 5000;

/// Enough for the deepest request. It is reserved, not used, until needed.
const STACK_BYTES: usize = 256 << 20;

/// Runs the call named `name`, without its `_json` ending.
///
/// On a thread of its own, because walking a deeply nested game takes more
/// stack than the caller may have left.
pub fn call(name: &str, request: &str) -> String {
    let run = || {
        let reply = match parse(request) {
            Ok(request) => answer(name, &request),
            Err(error) => failure(name, &error),
        };
        json::Dump::default().write(&reply)
    };
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK_BYTES);
        match thread.spawn_scoped(scope, run) {
            Ok(thread) => thread.join().unwrap_or_else(|panic| {
                let error = Error::new("RuntimeError", panic_text(&*panic));
                json::Dump::default().write(&failure(name, &error))
            }),
            Err(_) => run(),
        }
    })
}

/// The reply to a call, with `ok` and `schema` in it.
pub fn answer(name: &str, request: &Value) -> Value {
    let reply = catch_unwind(AssertUnwindSafe(|| run(name, request)))
        .unwrap_or_else(|panic| Err(Error::new("RuntimeError", panic_text(&*panic))));
    match reply {
        Ok(payload) => complete(payload),
        Err(error) => failure(name, &error),
    }
}

fn failure(name: &str, error: &Error) -> Value {
    let summary = format!("{}: {}", error.kind, error.message);
    let detail = format!("The call {name:?} of the chess core failed.\n{summary}");
    complete(json!({"ok": false, "error": summary, "detail": detail}))
}

fn parse(request: &str) -> Result<Value> {
    if request.is_empty() {
        return Ok(Value::Null);
    }
    if nesting(request) > MAX_NESTING {
        return Err(Error::value("the request is nested too deeply"));
    }
    let mut reader = serde_json::Deserializer::from_str(request);
    reader.disable_recursion_limit();
    Value::deserialize(&mut reader)
        .and_then(|value| reader.end().map(|()| value))
        .map_err(|error| Error::new("JSONDecodeError", error.to_string()))
}

/// How deep the lists and objects of a JSON text go.
fn nesting(text: &str) -> usize {
    let (mut depth, mut deepest) = (0_usize, 0);
    let (mut in_string, mut is_escaped) = (false, false);
    for byte in text.bytes() {
        match byte {
            _ if is_escaped => is_escaped = false,
            b'\\' if in_string => is_escaped = true,
            b'"' => in_string = !in_string,
            b'[' | b'{' if !in_string => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b']' | b'}' if !in_string => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

/// An area's bridge calls; `None` for a name that is not one of them.
type Area = fn(&str, &Value) -> Option<Result<Value>>;

fn run(name: &str, request: &Value) -> Result<Value> {
    let areas: [Area; 8] = [
        crate::core::bridge::call,
        crate::audit::bridge::call,
        crate::engine::bridge::call,
        crate::layout::bridge::call,
        crate::render::bridge::call,
        crate::tools::bridge_call,
        crate::translate::bridge::call,
        crate::vision::bridge::call,
    ];
    areas
        .iter()
        .find_map(|area| area(name, request))
        .unwrap_or_else(|| Err(Error::new("AttributeError", format!("no bridge call {name:?}"))))
}

fn complete(payload: Value) -> Value {
    let mut reply = match payload {
        Value::Object(reply) => reply,
        other => Map::from_iter([("result".to_string(), other)]),
    };
    reply.entry("ok").or_insert(Value::Bool(true));
    reply.insert("schema".into(), json!(SCHEMA));
    Value::Object(reply)
}

/// A refusal in the call's own words, as opposed to a failure of the call.
pub fn refusal(reason: impl Into<String>) -> Value {
    json!({"ok": false, "error": reason.into()})
}

/// What a panic said, for reporting it as an ordinary failure.
pub fn panic_text(panic: &(dyn std::any::Any + Send)) -> String {
    let text = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied());
    format!("internal error in the chess core: {}", text.unwrap_or("unknown"))
}
