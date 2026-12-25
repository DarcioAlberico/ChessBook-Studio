//! The C++ layer's calls answered by this area.

use crate::error::Result;
use crate::json::Value;

pub fn call(_name: &str, _request: &Value) -> Option<Result<Value>> {
    None
}
