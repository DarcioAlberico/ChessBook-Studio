//! Chess font profiles.
//!
//! A profile says how one font encodes a board: which character is an empty
//! light square, which a black knight on a dark one, which draw the frame.
//! Every family does it differently, so profiles are derived from the font file
//! (chessbook/tools/derive_font_profile.py). They are JSON files beside the
//! Python package, and in this crate as well, for a program that has no package
//! around it; users add theirs in `~/.chessbook/fontprofiles/`.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use indexmap::IndexMap;

use crate::error::{Error, Result};
use crate::json::{self, Get, Map, Value, json};
use crate::pystr;

/// The eight parts of a frame, named for where they sit around the board.
pub const FRAME_ROLES: [&str; 8] =
    ["top_left", "top", "top_right", "left", "right", "bottom_left", "bottom", "bottom_right"];

/// Character by role, in the order the profile lists them.
pub type Characters = IndexMap<String, String>;

#[derive(Clone, Debug, PartialEq)]
pub struct FontProfile {
    pub identifier: String,
    pub display_name: String,
    pub family: String,
    /// `light` and `dark`, each from a FEN letter or `empty` to a character.
    pub squares: IndexMap<String, Characters>,
    pub borders: IndexMap<String, Characters>,
    pub source_file: String,
    pub symbol_encoded: bool,
    pub license: String,
    pub bundled: bool,
    pub line_height: f64,
    pub letter_spacing: f64,
    pub derivation: Map<String, Value>,
}

fn profile_error(message: String) -> Error {
    Error::new("ProfileError", message)
}

/// `repr` of an identifier that may be missing.
fn quoted(value: &Value) -> String {
    match value {
        Value::Null => "None".into(),
        value => pystr::repr(&json::text_of(value)),
    }
}

fn characters(value: &Value) -> Characters {
    value
        .as_object()
        .into_iter()
        .flatten()
        .map(|(role, text)| (role.clone(), json::text_of(text)))
        .collect()
}

impl FontProfile {
    /// Builds a profile, checking what a diagram cannot be drawn without.
    pub fn from_value(data: &Value) -> Result<FontProfile> {
        let squares = data.entries("squares");
        for shade in ["light", "dark"] {
            let name = quoted(data.field("id"));
            let characters = squares
                .get(shade)
                .ok_or_else(|| profile_error(format!("profile {name} has no {shade} squares")))?;
            if characters.get("empty").is_none() {
                return Err(profile_error(format!("profile {name} has no empty {shade} square")));
            }
        }
        let border = data.entries("border");
        // Older hand-written profiles have a single, flat frame.
        let borders = if !border.is_empty() && border.values().all(Value::is_string) {
            IndexMap::from([("thin".to_string(), characters(&Value::Object(border)))])
        } else {
            border.iter().map(|(name, frame)| (name.clone(), characters(frame))).collect()
        };
        let identifier = data.some_text("id");
        let display_name = data.some_text("display_name");
        let metrics = data.field("metrics");
        Ok(FontProfile {
            family: data.some_text("family").or_else(|| display_name.clone()).unwrap_or_default(),
            display_name: display_name
                .or_else(|| identifier.clone())
                .unwrap_or_else(|| "Unnamed".into()),
            identifier: identifier.unwrap_or_else(|| "unnamed".into()),
            squares: squares.iter().map(|(name, map)| (name.clone(), characters(map))).collect(),
            borders,
            source_file: data.text("source_file"),
            symbol_encoded: data.flag("symbol_encoded"),
            license: data.text("license"),
            bundled: data.flag("bundled"),
            line_height: metrics.number("line_height", 1.0),
            letter_spacing: metrics.number("letter_spacing", 0.0),
            derivation: data.entries("derivation"),
        })
    }

    pub fn to_value(&self) -> Value {
        json!({
            "id": self.identifier,
            "display_name": self.display_name,
            "family": self.family,
            "source_file": self.source_file,
            "symbol_encoded": self.symbol_encoded,
            "license": self.license,
            "bundled": self.bundled,
            "squares": self.squares,
            "border": self.borders,
            "metrics": {
                "line_height": self.line_height,
                "letter_spacing": self.letter_spacing,
            },
            "derivation": self.derivation,
        })
    }

    /// The character for a piece, by FEN letter, or for an empty square.
    pub fn square(&self, piece: Option<char>, is_light: bool) -> Result<&str> {
        let shade = if is_light { "light" } else { "dark" };
        let key = piece.map_or_else(|| "empty".to_string(), String::from);
        self.squares.get(shade).and_then(|shade| shade.get(&key)).map(String::as_str).ok_or_else(
            || {
                let quoted = pystr::repr(&key);
                profile_error(format!("{} has no character for {quoted}", self.identifier))
            },
        )
    }

    /// A frame by name, or whatever frame the font does carry: the wrong weight
    /// is a cosmetic problem, a missing frame is a broken diagram.
    pub fn border_style(&self, name: &str) -> Option<&Characters> {
        if matches!(name, "none" | "") {
            return None;
        }
        self.borders.get(name).or_else(|| self.borders.values().next())
    }
}

/// The shipped profiles, by identifier.
macro_rules! shipped {
    ($($name:literal),+ $(,)?) => {
        [$((
            $name,
            include_str!(concat!(
                "../../../../../src/Resource_Files/python3lib/sigil_chess/render/profiles/",
                $name,
                ".json"
            )),
        )),+]
    };
}

const SHIPPED: [(&str, &str); 18] = shipped![
    "chess-7",
    "chess-adventurer",
    "chess-alfonso-x",
    "chess-cases",
    "chess-condal",
    "chess-harlequin",
    "chess-kingdom",
    "chess-leipzig",
    "chess-line",
    "chess-lucena",
    "chess-magnetic",
    "chess-maya",
    "chess-mediaeval",
    "chess-millennia-d",
    "chess-millennia-l",
    "chess-motif",
    "chessalpha",
    "chessmerida",
];

/// Where a profile is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// In this program, with its text.
    Shipped(&'static str),
    File(PathBuf),
}

impl Origin {
    /// The file it is in, if it is in one.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Origin::Shipped(_) => None,
            Origin::File(path) => Some(path),
        }
    }
}

static BUILTIN_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Has the shipped profiles read from a folder rather than from this program.
/// The Python package tells where each of them is, and only it knows that.
pub fn set_builtin_dir(directory: &str) {
    *BUILTIN_DIR.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(directory.into());
}

pub fn user_profile_dir() -> PathBuf {
    match std::env::var_os("CHESSBOOK_PROFILE_DIR") {
        Some(directory) if !directory.is_empty() => directory.into(),
        _ => std::env::home_dir().unwrap_or_default().join(".chessbook").join("fontprofiles"),
    }
}

/// Every profile that can be loaded, by identifier. A user's own comes before a
/// shipped one of the same name, so that a shipped one can be corrected.
pub fn available_profiles() -> IndexMap<String, Origin> {
    let builtin = BUILTIN_DIR.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let mut found = IndexMap::new();
    if builtin.is_none() {
        found.extend(SHIPPED.map(|(name, text)| (name.to_string(), Origin::Shipped(text))));
    }
    for directory in builtin.into_iter().chain([user_profile_dir()]) {
        let entries = std::fs::read_dir(directory).into_iter().flatten().flatten();
        let mut paths: Vec<PathBuf> = entries.map(|entry| entry.path()).filter(is_json).collect();
        paths.sort();
        for path in paths {
            if let Some(stem) = path.file_stem() {
                let name = stem.to_string_lossy().into_owned();
                found.insert(name, Origin::File(path));
            }
        }
    }
    found
}

fn is_json(path: &PathBuf) -> bool {
    let extension = Path::new(path).extension();
    extension
        .is_some_and(|text| text == "json" || cfg!(windows) && text.eq_ignore_ascii_case("json"))
}

pub fn load_profile(identifier: &str) -> Result<FontProfile> {
    let profiles = available_profiles();
    let Some(origin) = profiles.get(identifier) else {
        let mut known: Vec<&str> = profiles.keys().map(String::as_str).collect();
        known.sort_unstable();
        let known = if known.is_empty() { "none".into() } else { known.join(", ") };
        return Err(profile_error(format!(
            "unknown font profile {}; available: {known}",
            pystr::repr(identifier)
        )));
    };
    let text = match origin {
        Origin::Shipped(text) => Cow::Borrowed(*text),
        Origin::File(path) => std::fs::read_to_string(path)?.into(),
    };
    let data: Value = serde_json::from_str(&text)
        .map_err(|error| Error::new("JSONDecodeError", error.to_string()))?;
    FontProfile::from_value(&data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_profile_is_in_the_program() {
        let folder = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../src/Resource_Files/python3lib/sigil_chess/render/profiles"
        );
        let files = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
        let mut names: Vec<String> = files
            .filter(is_json)
            .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort_unstable();
        assert_eq!(names, SHIPPED.map(|(name, _)| name));
        for (name, text) in SHIPPED {
            let profile = FontProfile::from_value(&serde_json::from_str(text).unwrap()).unwrap();
            assert_eq!(profile.identifier, name);
        }
    }

    #[test]
    fn a_profile_is_there_without_a_package_around() {
        assert!(SHIPPED.iter().all(|(name, _)| available_profiles().contains_key(*name)));
        assert_eq!(load_profile("chessmerida").unwrap().display_name, "Chess Merida");
        let error = load_profile("nothing").unwrap_err();
        assert!(error.message.contains("chessmerida"), "{}", error.message);
    }
}
