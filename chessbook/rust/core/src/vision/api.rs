//! The `vision.*` calls.

use super::array::Grey;
use super::batch::{Item, scan_images};
use super::caption::side_to_move;
use super::decode::{self, on_white_paper};
use super::detect::{CONFIDENT, FenDetection, Hints, detect_fen};
use super::locate::{BoardBox, locate_board};
use super::orient::{self, Grid, detect_orientation, facing, orientation_from_pieces};
use super::services::EXTERNAL_SERVICES;
use super::templates::{
    self, CELL, CELL_INSET, CLASSES, TemplateSet, class_of, fit_cell, load_sets, normalised,
    trim_cell,
};
use crate::api::{bytes_arg, bytes_value};
use crate::board::Color;
use crate::error::{Error, Result};
use crate::json::{self, Get, Value, json};

/// Runs a call; `None` when this area has no such function.
pub fn call(function: &str, args: &Value) -> Option<Result<Value>> {
    Some(match function {
        "constants" => Ok(json!({
            "cell": CELL,
            "cell_inset": CELL_INSET,
            "classes": CLASSES,
            "confident": CONFIDENT,
            "ranks": orient::RANKS,
            "files": orient::FILES,
        })),
        "detect_fen" => Ok(read(args)),
        "locate_board" => picture(args.field("image")).map(|grey| {
            let (board, note) = match locate_board(grey.view()) {
                Ok((board, note)) => (Some(box_value(&board)), note),
                Err(reason) => (None, reason),
            };
            json!({"box": board, "note": note})
        }),
        "inset" => Ok(json!(
            board_box(args.field("box"))
                .inset(args.number("fraction", 0.0))
                .map(|board| box_value(&board))
        )),
        "detect_orientation" => picture(args.field("image")).map(|grey| {
            let grid = args.field("grid").as_array().map(|_| grid(args.field("grid")));
            detect_orientation(grey.view(), &board_box(args.field("box")), grid.as_ref()).to_value()
        }),
        "orientation_from_pieces" => {
            Ok(orientation_from_pieces(&grid(args.field("grid"))).to_value())
        }
        "on_white_paper" => {
            bytes_arg(args, "pixels").map(|pixels| bytes_value(&on_white_paper(&pixels)))
        }
        "side_to_move_from_caption" => {
            Ok(side_to_move(&args.text("caption")).map_or(Value::Null, |found| {
                let value = if found.side.is_white() { "w" } else { "b" };
                json!({"value": value, "evidence": found.evidence})
            }))
        }
        "scan_images" => Ok(scan(args)),
        "services" => Ok(EXTERNAL_SERVICES
            .iter()
            .map(|service| {
                json!({
                    "identifier": service.identifier,
                    "display_name": service.display_name,
                    "url": service.url,
                    "author": service.author,
                    "notes": service.notes,
                    "has_documented_api": service.has_documented_api,
                })
            })
            .collect()),
        "available_sets" => Ok(load_sets().iter().map(|set| json!(set.identifier)).collect()),
        "load_sets" => Ok(load_sets().iter().map(set_value).collect()),
        "trim_cell" => {
            picture(args.field("image")).map(|grey| grey_value(&trim_cell(grey.view()).to_grey()))
        }
        "fit_cell" => picture(args.field("image")).map(|grey| grey_value(&fit_cell(grey.view()))),
        "normalise_cell" => picture(args.field("image")).map(|grey| {
            let cell = fit_cell(grey.view());
            grey_value(&Grey { data: normalised(&cell.data), ..cell })
        }),
        _ => return None,
    })
}

/// The orientation asked for; anything but a colour is to be worked out.
pub fn orientation(args: &Value) -> Option<Color> {
    match args.text("orientation").as_str() {
        "white" => Some(Color::White),
        "black" => Some(Color::Black),
        _ => None,
    }
}

fn read(args: &Value) -> Value {
    let grey = match picture(args.field("image")) {
        Ok(grey) => grey,
        Err(error) => {
            let reason = format!("the image could not be read: {error}");
            return detection_fields(&FenDetection::nothing(Some(reason)));
        }
    };
    let caption = args.text("caption");
    let hints = Hints { orientation: orientation(args), caption: &caption, ..Hints::default() };
    let own: Vec<TemplateSet> = args.list("template_sets").iter().map(template_set).collect();
    let sets = if own.is_empty() { load_sets() } else { &own };
    detection_fields(&detect_fen(grey.view(), hints, sets, args.flag_or("repair", true)))
}

/// Every field of a reading, the numbers in full.
fn detection_fields(read: &FenDetection) -> Value {
    let squares: Vec<Value> = read
        .squares
        .iter()
        .map(|square| {
            json!({
                "square": square.square,
                "piece": square.piece,
                "is_light": square.is_light,
                "confidence": square.confidence,
                "fit": square.fit,
                "runner_up": square.runner_up,
            })
        })
        .collect();
    json!({
        "placement": read.placement,
        "side_to_move": read.side_letter(),
        "castling": read.castling,
        "confidence": read.confidence,
        "squares": squares,
        "inferred_fields": read.inferred_fields,
        "template_set": read.template_set,
        "board_box": read.board_box.as_ref().map(box_value),
        "orientation": facing(read.orientation),
        "orientation_source": read.orientation_source.name(),
        "orientation_confidence": read.orientation_confidence,
        "side_to_move_source": read.side_to_move_source.name(),
        "side_to_move_evidence": read.side_to_move_evidence,
        "repaired": read.repaired,
        "warnings": read.warnings,
    })
}

fn scan(args: &Value) -> Value {
    let items: Vec<Item> = args.list("images").iter().map(item).collect();
    let result = scan_images(&items, orientation(args));
    let entries: Vec<Value> = result.entries.iter().map(|entry| entry.to_fields()).collect();
    json!({"entries": entries, "skipped": result.skipped})
}

/// One picture of a batch, as callers describe it.
pub fn item(value: &Value) -> Item {
    let path = value.some_text("path").unwrap_or_default();
    Item {
        bookpath: value.some_text("bookpath").unwrap_or_else(|| path.clone()),
        path,
        caption: value.some_text("caption").unwrap_or_default(),
        bytes: value.integer("bytes", 0),
    }
}

fn box_value(board: &BoardBox) -> Value {
    json!([board.top, board.left, board.height, board.width])
}

fn board_box(value: &Value) -> BoardBox {
    let size = |index: usize| {
        let number = value.get(index).and_then(json::integer_of).unwrap_or(0);
        usize::try_from(number.clamp(0, i64::from(i32::MAX))).unwrap_or(0)
    };
    BoardBox { top: size(0), left: size(1), height: size(2), width: size(3) }
}

fn piece(value: &Value) -> Option<char> {
    value.as_str()?.chars().next()
}

fn grid(value: &Value) -> Grid {
    std::array::from_fn(|row| std::array::from_fn(|column| piece(&value[row][column])))
}

/// A picture: the path of a file, or `{"pixels", "shape", "dtype"}`. Channels
/// are averaged, unless `on_paper` says that the last of four is the alpha.
fn picture(value: &Value) -> Result<Grey> {
    if let Some(path) = value.as_str() {
        return decode::open(path);
    }
    let bytes = bytes_arg(value, "pixels")?;
    let shape: Vec<usize> = value
        .integers("shape")
        .into_iter()
        .map(|size| usize::try_from(size).map_err(|_| Error::value("negative dimensions")))
        .collect::<Result<_>>()?;
    let (height, width, channels) = match shape[..] {
        [height, width] => (height, width, 1),
        [height, width, channels] if channels > 0 => (height, width, channels),
        _ => return Err(Error::value("a picture has two or three dimensions")),
    };
    let data: Vec<f64> = if value.flag("on_paper") {
        on_white_paper(&bytes).into_iter().map(f64::from).collect()
    } else {
        let levels: Vec<f64> = if value.text("dtype") == "uint8" {
            bytes.iter().copied().map(f64::from).collect()
        } else {
            bytes.as_chunks::<8>().0.iter().map(|bytes| f64::from_le_bytes(*bytes)).collect()
        };
        if channels == 1 {
            levels
        } else {
            levels.chunks_exact(channels).map(super::array::mean).collect()
        }
    };
    if height.checked_mul(width) != Some(data.len()) {
        return Err(Error::value("the pixels do not fill the picture"));
    }
    Ok(Grey::new(height, width, data))
}

fn cell_bytes(data: &[f64]) -> Value {
    bytes_value(&data.iter().flat_map(|level| level.to_le_bytes()).collect::<Vec<u8>>())
}

fn grey_value(grey: &Grey) -> Value {
    json!({"shape": [grey.height, grey.width], "pixels": cell_bytes(&grey.data)})
}

fn set_value(set: &TemplateSet) -> Value {
    let cells = [true, false].into_iter().flat_map(|is_light| {
        templates::CLASSES.iter().enumerate().filter_map(move |(class, piece)| {
            Some(json!([piece, is_light, cell_bytes(set.cell(class, is_light)?)]))
        })
    });
    json!({
        "identifier": set.identifier,
        "display_name": set.display_name,
        "source": set.source,
        "cells": cells.collect::<Vec<_>>(),
    })
}

fn template_set(value: &Value) -> TemplateSet {
    let texts = ["identifier", "display_name", "source"].map(|key| value.text(key));
    let [identifier, display_name, source] = texts;
    let mut set = TemplateSet::new(identifier, display_name, source);
    for cell in value.list("cells") {
        let holder = json!({"pixels": cell[2]});
        let data = bytes_arg(&holder, "pixels").unwrap_or_default();
        let levels = data.as_chunks::<8>().0.iter().map(|bytes| f64::from_le_bytes(*bytes));
        let levels: Vec<f64> = levels.collect();
        if let Some(class) = class_of(piece(&cell[0]))
            && levels.len() == CELL * CELL
        {
            set.insert(class, json::truthy(&cell[1]), levels);
        }
    }
    set
}
