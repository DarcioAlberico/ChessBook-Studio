//! What a translation needs from outside the program: the services,
//! the memory of what they answered, and the EPUB file.
//!
//! The rules are the core's. This crate is apart from it so that what only
//! wants those does not link a network stack and a database.
//!
//! Copyright (C) 2026 ChessBook Studio contributors.
//! Licensed under the GNU General Public License v3 or later.

pub mod archive;
pub mod memory;
pub mod model;
pub mod proxy;
pub mod translator;
pub mod wait;
pub mod web;
