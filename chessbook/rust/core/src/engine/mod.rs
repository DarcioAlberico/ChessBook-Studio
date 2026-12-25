//! UCI engines: finding them, asking them, and judging a game.
//!
//! An engine is an optional part of the program. A book is written by a person;
//! the engine is there to catch the line that does not work and to say which
//! positions are worth a diagram. Without one everything here says so, and
//! nothing fails.

pub mod analysis;
pub mod api;
pub mod bridge;
pub mod discovery;
mod process;
pub mod score;
pub mod session;
pub mod uci;
