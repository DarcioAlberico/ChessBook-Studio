//! ChessBook Studio -- chess domain core.
//!
//! Every piece of chess logic in the application lives here. The program,
//! `chessbook/studio`, uses this crate itself; the Python package `sigil_chess` is the surface plugins and
//! scripts import, and forwards to this crate.
//!
//! Copyright (C) 2026 ChessBook Studio contributors.
//! Licensed under the GNU General Public License v3 or later.

pub mod api;
pub mod audit;
pub mod base64;
pub mod board;
pub mod bridge;
pub mod core;
pub mod engine;
pub mod error;
pub mod hash;
pub mod json;
pub mod layout;
pub mod polyglot;
pub mod pystr;
pub mod regexes;
pub mod render;
pub mod tools;
pub mod translate;
pub mod vision;
