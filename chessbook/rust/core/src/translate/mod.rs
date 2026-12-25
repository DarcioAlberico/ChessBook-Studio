//! Translating comments and books, with the notation kept out of reach.
//!
//! A translation service is good at prose and rewrites chess notation when it
//! can. Everything it must not touch is hidden behind a numbered sentinel
//! ([`sentinel`]), and its answer is refused unless every sentinel came back.
//!
//! [`run`] takes a whole book through a service. The requests themselves are
//! the caller's: this module prepares what is sent and reads what is answered
//! ([`service`]), says what to do when nothing is ([`attempts`]), and never
//! opens a connection.

pub mod api;
pub mod attempts;
pub mod bridge;
pub mod comment;
pub mod document;
pub mod entities;
pub mod glossary;
pub mod glossary_file;
pub mod language;
pub mod literal;
pub mod markup;
pub mod notation;
pub mod protect;
pub mod qa;
pub mod run;
mod seed;
pub mod sentinel;
pub mod service;
mod similarity;
