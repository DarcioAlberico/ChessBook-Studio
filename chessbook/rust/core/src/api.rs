//! Calls by name, with JSON in and JSON out.
//!
//! This is what a binding needs and nothing more: the Python package forwards
//! every public function here, so there is one signature to bind instead of a
//! hundred. Names are `area.function`.
//!
//! Binary data travels as `{"$bytes": "<base64>"}`; a binding turns it into
//! its own byte type.

use crate::base64;
use crate::error::{Error, Result};
use crate::json::{Get, Value, json};

/// Runs the function called `name`.
pub fn call(name: &str, args: &Value) -> Result<Value> {
    let (area, function) = name.split_once('.').unwrap_or((name, ""));
    let reply = match area {
        "audit" => crate::audit::api::call(function, args),
        "core" => crate::core::api::call(function, args),
        "engine" => crate::engine::api::call(function, args),
        "layout" => crate::layout::api::call(function, args),
        "render" => crate::render::api::call(function, args),
        "tools" => crate::tools::call(function, args),
        "translate" => crate::translate::api::call(function, args),
        "vision" => crate::vision::api::call(function, args),
        _ => None,
    };
    reply.unwrap_or_else(|| Err(Error::new("AttributeError", format!("no native call {name:?}"))))
}

pub fn bytes_value(data: &[u8]) -> Value {
    json!({"$bytes": base64::encode(data)})
}

/// The bytes at `key`, whether they came as bytes or as text.
pub fn bytes_arg(args: &Value, key: &str) -> Result<Vec<u8>> {
    match args.field(key) {
        Value::String(text) => Ok(text.clone().into_bytes()),
        value => base64::decode(&value.text("$bytes")),
    }
}
