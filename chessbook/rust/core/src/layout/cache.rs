//! Incremental rebuild.
//!
//! Each game's finished XHTML and its diagrams are stored under a key made of
//! the game's content and every option that could change its output. Change one
//! move and that game alone is typeset again.
//!
//! Nothing that spans games is cached. Chapters, indexes and the package are
//! cheap, and caching them would mean invalidating on edits to other games,
//! which is where incremental builds go wrong.
//!
//! The cache is a JSON file outside the book. A stale one costs a slow build,
//! never a wrong one: a key that does not match is a miss.

use std::collections::HashSet;
use std::path::Path;

use indexmap::IndexMap;

use crate::core::eco::classify_game;
use crate::core::endgame::{EndgameResult, classify_endgame};
use crate::core::game::{Game, Texts, texts_from};
use crate::core::themes::{ThemeTag, collect_themes};
use crate::error::Result;
use crate::hash::sha256_hex;
use crate::json::{Dump, Get, Map, Value, json};

/// Raised whenever a change to the renderers would make stored output wrong.
pub const CACHE_VERSION: i64 = 1;

/// What the indexes need to know about a game. Each costs a replay or a scan,
/// so a rebuild keeps them rather than finding them out again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameFacts {
    pub eco: String,
    pub opening_name: String,
    pub endgame: EndgameResult,
    pub themes: Vec<ThemeTag>,
    /// The themes a human marked. Which of the two lists a book's index is made
    /// from is a setting.
    pub manual_themes: Vec<ThemeTag>,
}

impl GameFacts {
    pub fn derive(game: &Game) -> GameFacts {
        let found = classify_game(game, true);
        let named = game.opening_name.clone().filter(|name| !name.is_empty());
        GameFacts {
            eco: found.code,
            opening_name: named.unwrap_or(found.name),
            endgame: classify_endgame(game),
            themes: collect_themes(game, true),
            manual_themes: collect_themes(game, false),
        }
    }

    pub fn to_value(&self) -> Value {
        let themes = |tags: &[ThemeTag]| tags.iter().map(ThemeTag::to_value).collect::<Value>();
        json!({
            "eco": self.eco,
            "opening_name": self.opening_name,
            "endgame": self.endgame.to_value(),
            "themes": themes(&self.themes),
            "manual_themes": themes(&self.manual_themes),
        })
    }

    pub fn from_value(data: &Value) -> GameFacts {
        let themes = |key| data.list(key).iter().map(ThemeTag::from_value).collect();
        GameFacts {
            eco: data.text("eco"),
            opening_name: data.text("opening_name"),
            endgame: EndgameResult::from_value(data.field("endgame")),
            themes: themes("themes"),
            manual_themes: themes("manual_themes"),
        }
    }
}

/// One game's finished output.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CacheEntry {
    pub html: String,
    /// The diagrams this game produced, by href. They are named by content, so
    /// two games that share a position store the same one.
    pub diagrams: Texts,
    pub diagram_count: usize,
    pub eco: Option<String>,
    pub opening_name: Option<String>,
    pub facts: GameFacts,
}

impl CacheEntry {
    pub fn to_value(&self) -> Value {
        json!({
            "html": self.html,
            "diagrams": self.diagrams,
            "diagram_count": self.diagram_count,
            "eco": self.eco,
            "opening_name": self.opening_name,
            "facts": self.facts.to_value(),
        })
    }

    pub fn from_value(data: &Value) -> CacheEntry {
        CacheEntry {
            html: data.text("html"),
            diagrams: texts_from(&data.entries("diagrams")),
            diagram_count: data.integer("diagram_count", 0).try_into().unwrap_or(0),
            eco: data.field("eco").as_str().map(String::from),
            opening_name: data.field("opening_name").as_str().map(String::from),
            facts: GameFacts::from_value(data.field("facts")),
        }
    }
}

/// A stable hash of a game's content.
///
/// Taken from the model rather than from the PGN, so that a file another
/// program reformatted does not invalidate a book whose games did not change.
/// The two fields the builder writes back are left out, or a second build would
/// never hit; the tags they come from are in the headers, which are hashed.
pub fn game_digest(game: &Game) -> String {
    let mut data = game.to_value();
    if let Some(fields) = data.as_object_mut() {
        fields.shift_remove("eco");
        fields.shift_remove("opening_name");
    }
    let text = Dump { sort_keys: true, compact: true, ..Dump::default() }.write(&data);
    sha256_hex(text.as_bytes())[..32].into()
}

/// Finished output of games, by content and options.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildCache {
    pub entries: IndexMap<String, CacheEntry>,
    pub hits: usize,
    pub misses: usize,
    /// The keys this build used. The rest belong to games that were deleted or
    /// edited.
    live: HashSet<String>,
}

impl BuildCache {
    /// A cache with entries as [`CacheEntry::to_value`] writes them.
    pub fn from_entries(entries: &Map<String, Value>) -> BuildCache {
        BuildCache {
            entries: entries
                .iter()
                .map(|(key, entry)| (key.clone(), CacheEntry::from_value(entry)))
                .collect(),
            ..BuildCache::default()
        }
    }

    /// The number is part of the key because a book prints it.
    pub fn key(digest: &str, number: usize, fingerprint: &str) -> String {
        format!("{digest}:{number}:{fingerprint}")
    }

    /// Starts a build.
    pub fn begin(&mut self) {
        (self.hits, self.misses) = (0, 0);
        self.live.clear();
    }

    pub fn get(&mut self, key: &str) -> Option<&CacheEntry> {
        self.live.insert(key.into());
        let entry = self.entries.get(key);
        match entry {
            Some(_) => self.hits += 1,
            None => self.misses += 1,
        }
        entry
    }

    pub fn put(&mut self, key: String, entry: CacheEntry) {
        self.live.insert(key.clone());
        self.entries.insert(key, entry);
    }

    /// Drops what the last build did not use, or a cache would grow by one entry
    /// for every edit, forever.
    pub fn prune(&mut self) {
        self.entries.retain(|key, _| self.live.contains(key));
    }

    pub fn stats(&self) -> Value {
        json!({"hits": self.hits, "misses": self.misses, "entries": self.entries.len()})
    }

    pub fn to_value(&self) -> Value {
        let entries: Map<String, Value> =
            self.entries.iter().map(|(key, entry)| (key.clone(), entry.to_value())).collect();
        json!({"version": CACHE_VERSION, "entries": entries})
    }

    /// Reads a cache; an empty one if it is from another version, or not one.
    pub fn from_value(data: &Value) -> BuildCache {
        let entries = data.entries("entries");
        if data.integer("version", 0) != CACHE_VERSION || !entries.values().all(Value::is_object) {
            return BuildCache::default();
        }
        BuildCache::from_entries(&entries)
    }

    /// Writes the cache beside its place and moves it there, so that a crash
    /// cannot leave half of one.
    pub fn save(&self, path: &str) -> Result<()> {
        if let Some(directory) = Path::new(path).parent() {
            std::fs::create_dir_all(directory)?;
        }
        let temporary = format!("{path}.tmp");
        std::fs::write(
            &temporary,
            Dump { compact: true, ..Dump::default() }.write(&self.to_value()),
        )?;
        Ok(std::fs::rename(temporary, path)?)
    }

    /// Reads a cache from disk. Whatever goes wrong gives an empty one: a cache
    /// is never the reason a build fails.
    pub fn load(path: &str) -> BuildCache {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        serde_json::from_str(&text).map(|data| BuildCache::from_value(&data)).unwrap_or_default()
    }
}
