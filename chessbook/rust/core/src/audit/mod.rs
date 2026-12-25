//! Checking a finished book: is the chess in it true, and what is in it?
//!
//! epubcheck proves that a book opens. A diagram that drifted from the move it
//! sits under is valid XHTML, opens in every reader and is wrong.

pub mod api;
pub mod bridge;
mod markup;
pub mod report;
pub mod validate;
