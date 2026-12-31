//! JSON values as the callers exchange them, read as leniently as Python does.
//!
//! Requests come from the program and from plugins, and a missing or null key
//! means "the default" everywhere.

pub use serde_json::{Map, Number, Value, json};

use crate::pystr;

/// Lenient access to an object's keys.
pub trait Get {
    fn field(&self, key: &str) -> &Value;

    /// The text at `key`, or an empty string.
    fn text(&self, key: &str) -> String {
        self.text_or(key, "")
    }

    /// The text at `key`; `default` when the key is absent or null.
    fn text_or(&self, key: &str, default: &str) -> String {
        match self.field(key) {
            Value::Null => default.to_string(),
            other => text_of(other),
        }
    }

    /// The text at `key`; `None` when absent, null or empty.
    fn some_text(&self, key: &str) -> Option<String> {
        Some(self.text(key)).filter(|text| !text.is_empty())
    }

    /// The text at `key`; `default` when there is none, or it is empty.
    fn filled(&self, key: &str, default: &str) -> String {
        self.some_text(key).unwrap_or_else(|| default.to_string())
    }

    fn integer(&self, key: &str, default: i64) -> i64 {
        integer_of(self.field(key)).unwrap_or(default)
    }

    fn number(&self, key: &str, default: f64) -> f64 {
        match self.field(key) {
            Value::Number(n) => n.as_f64().unwrap_or(default),
            Value::String(s) => pystr::strip(s).parse().unwrap_or(default),
            Value::Bool(b) => f64::from(u8::from(*b)),
            _ => default,
        }
    }

    /// Python truth: absent, null, zero and empty are all false.
    fn flag(&self, key: &str) -> bool {
        truthy(self.field(key))
    }

    /// As `flag`, but an absent key takes `default`.
    fn flag_or(&self, key: &str, default: bool) -> bool {
        match self.field(key) {
            Value::Null => default,
            other => truthy(other),
        }
    }

    fn list(&self, key: &str) -> &[Value] {
        self.field(key).as_array().map_or(&[], Vec::as_slice)
    }

    fn texts(&self, key: &str) -> Vec<String> {
        self.list(key).iter().map(text_of).collect()
    }

    fn integers(&self, key: &str) -> Vec<i64> {
        self.list(key).iter().filter_map(integer_of).collect()
    }

    fn entries(&self, key: &str) -> Map<String, Value> {
        self.field(key).as_object().cloned().unwrap_or_default()
    }
}

impl Get for Value {
    fn field(&self, key: &str) -> &Value {
        self.get(key).unwrap_or(&Value::Null)
    }
}

impl Get for Map<String, Value> {
    fn field(&self, key: &str) -> &Value {
        self.get(key).unwrap_or(&Value::Null)
    }
}

/// `str(value)`.
pub fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) if n.is_f64() => float(n.as_f64().unwrap_or_default()),
        other => other.to_string(),
    }
}

/// `int(value)`, or nothing when it is not a number.
pub fn integer_of(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(text) => pystr::int(text),
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}

pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `repr(number)` for a float: `4.0`, `0.1`, `1e+16`, `1e-05`.
pub fn float(number: f64) -> String {
    if number.is_nan() {
        return "nan".into();
    }
    if number.is_infinite() {
        return if number > 0.0 { "inf" } else { "-inf" }.into();
    }
    let size = number.abs();
    if size != 0.0 && !(1e-4..1e16).contains(&size) {
        let text = format!("{number:e}");
        let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let (sign, power) = match exponent.strip_prefix('-') {
            Some(power) => ('-', power),
            None => ('+', exponent),
        };
        return format!("{digits}e{sign}{power:0>2}");
    }
    let text = number.to_string();
    if text.contains('.') { text } else { text + ".0" }
}

/// A float as a JSON number. JSON has none for infinities, which become zero.
pub fn float_number(number: f64) -> Number {
    Number::from_f64(number).unwrap_or_else(|| Number::from(0))
}

/// How `json.dumps` lays a value out.
#[derive(Clone, Copy, Default)]
pub struct Dump {
    pub sort_keys: bool,
    pub ensure_ascii: bool,
    /// `separators=(",", ":")` rather than the default `", "` and `": "`.
    pub compact: bool,
}

impl Dump {
    /// `json.dumps(value, ...)`, byte for byte.
    ///
    /// Hashes and cache keys are taken over this text, so a single different
    /// byte would rename every diagram in an existing book.
    pub fn write(self, value: &Value) -> String {
        let mut out = String::new();
        self.value(value, &mut out);
        out
    }

    fn value(self, value: &Value, out: &mut String) {
        let (comma, colon) = if self.compact { (",", ":") } else { (", ", ": ") };
        match value {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Number(n) if n.is_f64() => out.push_str(&float(n.as_f64().unwrap_or_default())),
            Value::Number(n) => out.push_str(&n.to_string()),
            Value::String(text) => self.string(text, out),
            Value::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push_str(comma);
                    }
                    self.value(item, out);
                }
                out.push(']');
            }
            Value::Object(entries) => {
                let mut entries: Vec<_> = entries.iter().collect();
                if self.sort_keys {
                    entries.sort_by(|a, b| a.0.cmp(b.0));
                }
                out.push('{');
                for (index, (key, item)) in entries.into_iter().enumerate() {
                    if index > 0 {
                        out.push_str(comma);
                    }
                    self.string(key, out);
                    out.push_str(colon);
                    self.value(item, out);
                }
                out.push('}');
            }
        }
    }

    fn string(self, text: &str, out: &mut String) {
        out.push('"');
        for c in text.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '\x08' => out.push_str("\\b"),
                '\x0c' => out.push_str("\\f"),
                '\0'..='\x1f' => out.push_str(&format!("\\u{:04x}", c as u32)),
                '\x7f'.. if self.ensure_ascii && c != '\x7f' => {
                    for unit in c.encode_utf16(&mut [0; 2]) {
                        out.push_str(&format!("\\u{unit:04x}"));
                    }
                }
                _ => out.push(c),
            }
        }
        out.push('"');
    }
}

/// `json.dumps(value, indent=2, ensure_ascii=False)`, for files people read.
pub fn pretty(value: &Value) -> String {
    fn write(value: &Value, indent: usize, out: &mut String) {
        let line = |out: &mut String, indent: usize| {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', indent));
        };
        match value {
            Value::Array(items) if !items.is_empty() => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    out.push_str(if index > 0 { "," } else { "" });
                    line(out, indent + 2);
                    write(item, indent + 2, out);
                }
                line(out, indent);
                out.push(']');
            }
            Value::Object(entries) if !entries.is_empty() => {
                out.push('{');
                for (index, (key, item)) in entries.iter().enumerate() {
                    out.push_str(if index > 0 { "," } else { "" });
                    line(out, indent + 2);
                    Dump::default().string(key, out);
                    out.push_str(": ");
                    write(item, indent + 2, out);
                }
                line(out, indent);
                out.push('}');
            }
            other => Dump::default().value(other, out),
        }
    }
    let mut out = String::new();
    write(value, 0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_matches_json_dumps() {
        let value = json!({"b": [1, 2.0, 1e-5, 1e16], "a": "é\u{1f600}\n\u{7f}", "c": null});
        assert_eq!(
            Dump { sort_keys: true, ensure_ascii: true, compact: false }.write(&value),
            "{\"a\": \"\\u00e9\\ud83d\\ude00\\n\u{7f}\", \"b\": [1, 2.0, 1e-05, 1e+16], \"c\": null}"
        );
        assert_eq!(Dump { compact: true, ..Dump::default() }.write(&json!([1, "é"])), "[1,\"é\"]");
    }
}
