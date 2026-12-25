//! The error every fallible call returns.

use std::fmt;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// A failure, named after the Python exception callers know it as.
///
/// The name matters because it is shown: a bridge reply reads
/// `"IllegalMoveError: illegal san: ..."`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub kind: &'static str,
    pub message: String,
}

impl Error {
    pub fn new(kind: &'static str, message: impl Into<String>) -> Error {
        Error { kind, message: message.into() }
    }

    pub fn value(message: impl Into<String>) -> Error {
        Error::new("ValueError", message)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Error {
        let kind = match error.kind() {
            std::io::ErrorKind::NotFound => "FileNotFoundError",
            std::io::ErrorKind::PermissionDenied => "PermissionError",
            _ => "OSError",
        };
        Error::new(kind, error.to_string())
    }
}
