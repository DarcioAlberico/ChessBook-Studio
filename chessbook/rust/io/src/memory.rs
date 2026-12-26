//! The translations already paid for, in SQLite.

use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use sigil_chess::error::{Error, Result};

/// How long to wait for another plugin that is writing.
const BUSY: Duration = Duration::from_secs(30);

/// `original -> translation` for one pair of languages.
///
/// The table is the one the first TranslatePGN created, and all plugins share
/// it. Every write is a transaction of its own: a run spends its time waiting
/// for the network, and one left open meanwhile locks the others out.
pub struct Memory {
    connection: Connection,
    source: String,
    target: String,
}

impl Memory {
    pub fn open(path: &Path, source: &str, target: &str) -> Result<Memory> {
        // Without SQLITE_OPEN_URI, which would read a meaning into some names.
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = Connection::open_with_flags(path, flags).map_err(failed)?;
        connection.busy_timeout(BUSY).map_err(failed)?;
        connection
            .execute(
                "CREATE TABLE IF NOT EXISTS translations (
                    original TEXT NOT NULL,
                    source TEXT NOT NULL,
                    target TEXT NOT NULL,
                    translated TEXT NOT NULL,
                    PRIMARY KEY (original, source, target)
                )",
                [],
            )
            .map_err(failed)?;
        Ok(Memory { connection, source: source.into(), target: target.into() })
    }

    pub fn get(&self, original: &str) -> Result<Option<String>> {
        self.connection
            .query_row(
                "SELECT translated FROM translations WHERE original=? AND source=? AND target=?",
                [original, &self.source, &self.target],
                |row| row.get(0),
            )
            .optional()
            .map_err(failed)
    }

    pub fn set(&self, original: &str, translated: &str) -> Result<()> {
        self.connection
            .execute(
                "INSERT OR REPLACE INTO translations(original, source, target, translated) \
                 VALUES (?, ?, ?, ?)",
                [original, &self.source, &self.target, translated],
            )
            .map(drop)
            .map_err(failed)
    }

    pub fn delete(&self, original: &str) -> Result<()> {
        self.connection
            .execute(
                "DELETE FROM translations WHERE original=? AND source=? AND target=?",
                [original, &self.source, &self.target],
            )
            .map(drop)
            .map_err(failed)
    }

    pub fn originals(&self) -> Result<Vec<String>> {
        let mut rows = self
            .connection
            .prepare("SELECT original FROM translations WHERE source=? AND target=?")
            .map_err(failed)?;
        let originals = rows.query_map([&self.source, &self.target], |row| row.get(0));
        originals.map_err(failed)?.collect::<Result<_, _>>().map_err(failed)
    }

    pub fn count(&self) -> Result<i64> {
        self.connection
            .query_row(
                "SELECT COUNT(*) FROM translations WHERE source=? AND target=?",
                [&self.source, &self.target],
                |row| row.get(0),
            )
            .map_err(failed)
    }
}

fn failed(error: rusqlite::Error) -> Error {
    Error::new("OSError", format!("translation memory: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_pair_of_languages_has_its_own() {
        let path = std::env::temp_dir().join(format!("sigil-chess-io-{}.db", std::process::id()));
        let pt = Memory::open(&path, "en", "pt").unwrap();
        let local = Memory::open(&path, "en", "pt@ollama").unwrap();
        pt.set("Hello", "Oi").unwrap();
        pt.set("Hello", "Olá").unwrap();
        // Nothing is left open, so the other connection writes at once.
        local.set("Hello", "E aí").unwrap();
        local.set("Bye", "Tchau").unwrap();
        local.delete("Bye").unwrap();
        assert_eq!(pt.get("Hello").unwrap().as_deref(), Some("Olá"));
        assert_eq!(local.get("Bye").unwrap(), None);
        assert_eq!((pt.count().unwrap(), local.originals().unwrap()), (1, vec!["Hello".into()]));
        drop((pt, local));
        std::fs::remove_file(path).unwrap();
    }
}
