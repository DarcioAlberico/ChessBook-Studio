//! The calls about diagrams in pictures.

use super::api;
use super::array::Grey;
use super::batch::{Reader, read_by_comparison, read_file, scan_images};
use super::decode;
use super::detect::{FenDetection, Hints};
use super::trained::is_part;
use crate::bridge::refusal;
use crate::error::{Error, Result};
use crate::json::{Get, Value, integer_of, json, text_of};
use crate::pystr;

pub fn call(name: &str, request: &Value) -> Option<Result<Value>> {
    Some(match name {
        "read_diagram" => read_diagram(request),
        "scan_diagrams" => scan_diagrams(request),
        _ => return None,
    })
}

/// Reads one picture, or the part of it the user drew a rectangle around when
/// the board could not be found by itself.
fn read_diagram(request: &Value) -> Result<Value> {
    let Some(path) = request.some_text("path") else {
        return Ok(refusal("no image was given to read"));
    };
    let caption = request.some_text("caption").unwrap_or_default();
    let hints =
        Hints { orientation: api::orientation(request), caption: &caption, ..Hints::default() };
    let detection = if request.flag("region") {
        read_region(&decode::open(&path)?, request.field("region"), hints, read_by_comparison)?
    } else {
        read_file(&path, hints)
    };
    Ok(json!({"detection": detection.to_value()}))
}

/// Reads the part of a picture that `region` says, or the whole of it when that
/// is too small to hold a board.
pub fn read_region(
    grey: &Grey,
    region: &Value,
    hints: Hints,
    read: Reader,
) -> Result<FenDetection> {
    let left = side(region, "left", 0)?.max(0);
    let top = side(region, "top", 0)?.max(0);
    let far = |start: i64, size: i64, limit: usize| start.saturating_add(size).min(limit as i64);
    let right = far(left, side(region, "width", grey.width)?, grey.width);
    let bottom = far(top, side(region, "height", grey.height)?, grey.height);
    let is_usable = right - left >= 32 && bottom - top >= 32;
    let size = |number: i64| usize::try_from(number).unwrap_or(0);
    let (top, left) = if is_usable { (size(top), size(left)) } else { (0, 0) };
    let view = if is_usable {
        grey.view().crop(top, left, size(bottom) - top, size(right) - left)
    } else {
        grey.view()
    };
    let mut detection = read(view, hints);
    // The caller draws the box on the whole picture, not on the crop.
    detection.shift(top, left);
    if is_usable {
        detection.is_part = is_part(grey.view(), &detection);
    }
    Ok(detection)
}

/// `int(region.get(key, default))`.
fn side(region: &Value, key: &str, default: usize) -> Result<i64> {
    match region.get(key) {
        None => Ok(default as i64),
        Some(Value::Null) => Err(Error::new(
            "TypeError",
            "int() argument must be a string, a bytes-like object or a real number, not 'NoneType'",
        )),
        Some(value) => integer_of(value).ok_or_else(|| {
            let text = pystr::repr(&text_of(value));
            Error::value(format!("invalid literal for int() with base 10: {text}"))
        }),
    }
}

/// Reads every picture of the book, worst first. It takes paths, because the
/// book lies unpacked on disk and moving its pictures through JSON would cost
/// more than reading them.
fn scan_diagrams(request: &Value) -> Result<Value> {
    let items: Vec<_> = request.list("images").iter().map(api::item).collect();
    Ok(json!({"scan": scan_images(&items, api::orientation(request)).to_value()}))
}
