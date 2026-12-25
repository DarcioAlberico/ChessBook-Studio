//! Cutting a chess font down to what a book uses.
//!
//! A diagram font carries about a hundred glyphs and a book's diagrams need
//! some forty of them. The awkward part is the character map: older chess fonts
//! keep their glyphs at U+F020 rather than U+0020, so the characters are taken
//! to the font's own addresses first, and the result is addressed by the plain
//! characters again, for CSS to reach.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;

use super::fontprofile::FontProfile;
use super::sfnt::{CharacterMap, Font};
use crate::error::{Error, Result};

/// Where symbol fonts keep their characters.
pub const SYMBOL_OFFSET: u32 = 0xf000;

/// Where installed fonts live, per platform.
pub const FONT_DIRS: [&str; 8] = [
    "%LOCALAPPDATA%\\Microsoft\\Windows\\Fonts",
    "%WINDIR%\\Fonts",
    "/usr/share/fonts",
    "/usr/local/share/fonts",
    "/Library/Fonts",
    "/System/Library/Fonts",
    "~/.fonts",
    "~/Library/Fonts",
];

/// A subset font ready to go into a book.
#[derive(Clone, Debug, PartialEq)]
pub struct EmbeddedFont {
    pub data: Vec<u8>,
    pub family: String,
    pub basename: String,
    pub characters: String,
    pub original_bytes: usize,
}

impl EmbeddedFont {
    pub fn saving(&self) -> f64 {
        match self.original_bytes {
            0 => 0.0,
            original => 1.0 - self.data.len() as f64 / original as f64,
        }
    }

    pub fn media_type(&self) -> &'static str {
        if self.basename.to_lowercase().ends_with(".otf") { "font/otf" } else { "font/ttf" }
    }
}

/// `~` and `%NAME%` replaced by what they stand for; left alone if unknown.
pub fn expand(directory: &str) -> PathBuf {
    if let Some(rest) = directory.strip_prefix('~')
        && (rest.is_empty() || rest.starts_with(['/', '\\']))
        && let Some(home) = std::env::home_dir()
    {
        return home.join(rest.trim_start_matches(['/', '\\']));
    }
    let mut out = String::new();
    let mut rest = directory;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.split_once('%') {
            Some((name, tail))
                if !name.is_empty()
                    && let Ok(value) = std::env::var(name) =>
            {
                out.push_str(&value);
                rest = tail;
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    (out + rest).into()
}

/// The font a profile describes, on this machine.
pub fn find_font_file(profile: &FontProfile, extra_dirs: &[String]) -> Option<PathBuf> {
    let name = &profile.source_file;
    if name.is_empty() {
        return None;
    }
    extra_dirs.iter().map(String::as_str).chain(FONT_DIRS).find_map(|directory| {
        let base = expand(directory);
        let direct = base.join(name);
        if direct.is_file() {
            return Some(direct);
        }
        files_below(&base).into_iter().find(|path| {
            let found = path.file_name().map(|found| found.to_string_lossy());
            found.is_some_and(|found| {
                found == name.as_str() || cfg!(windows) && found.eq_ignore_ascii_case(name)
            })
        })
    })
}

/// Every file in a directory and those inside it, not following links.
pub fn files_below(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => pending.push(entry.path()),
                Ok(_) => files.push(entry.path()),
                Err(_) => {}
            }
        }
    }
    files
}

/// Every character a diagram in this profile can need. All the squares are kept
/// even when a position does not use them, so that one font serves the book.
pub fn profile_character_set(profile: &FontProfile, border: &str) -> String {
    let squares = ["light", "dark"].into_iter().filter_map(|shade| profile.squares.get(shade));
    let frames = profile
        .borders
        .iter()
        .filter(|(name, _)| !profile.borders.contains_key(border) || *name == border)
        .map(|(_, frame)| frame);
    let used: BTreeSet<&str> =
        squares.chain(frames).flat_map(|part| part.values()).map(String::as_str).collect();
    used.into_iter().collect()
}

/// Cuts a font down to `characters`. Fails when none of them is in the font:
/// what came out would draw blanks.
pub fn subset_font(
    path: &Path,
    characters: &str,
    symbol_encoded: bool,
    family: &str,
) -> Result<EmbeddedFont> {
    let data = std::fs::read(path)?;
    let font = Font::parse(&data)?;
    let name = file_name(path);
    let maps = font.character_maps();
    if maps.is_empty() {
        return Err(Error::value(format!(
            "{name} has no readable character map; every cmap subtable in it is malformed, so \
             there is no way to tell which glyph draws which square"
        )));
    }
    let offset = if symbol_encoded { SYMBOL_OFFSET } else { 0 };
    let wanted: BTreeSet<u32> = characters.chars().map(u32::from).collect();
    let plain: CharacterMap =
        wanted.iter().filter_map(|&code| Some((code, glyph_for(&maps, code + offset)?))).collect();
    if plain.is_empty() {
        return Err(Error::value(format!(
            "{name} has none of the {} characters the profile asks for; the profile and the font \
             disagree about encoding",
            wanted.len()
        )));
    }
    embed(&font, path, data.len(), &plain, characters.into(), family)
}

/// A font in which the notation's own letters draw pieces.
///
/// Putting the font's knight character into the text would leave `nf3` where a
/// reader searches for `Nf3`. So the letter stays and the font moves: `N`
/// reaches the knight's glyph. `letters` goes from the letter the book prints
/// to the English one, and is per language because the letters collide: `R` is
/// a rook in English and a king in Portuguese. The glyphs are those of light
/// squares, which have no board of their own behind the piece.
pub fn figurine_font(
    profile: &FontProfile,
    path: &Path,
    letters: &IndexMap<String, String>,
    family: &str,
) -> Result<EmbeddedFont> {
    let data = std::fs::read(path)?;
    let font = Font::parse(&data)?;
    let maps = font.character_maps();
    if maps.is_empty() {
        return Err(Error::value(format!(
            "{} has no readable character map, so its pieces cannot be addressed",
            file_name(path)
        )));
    }
    let offset = if profile.symbol_encoded { SYMBOL_OFFSET } else { 0 };
    let light = profile.squares.get("light");
    let plain: CharacterMap = letters
        .iter()
        .filter_map(|(letter, piece)| {
            let square = light?.get(piece)?.chars().next()?;
            let glyph = glyph_for(&maps, u32::from(square) + offset)?;
            Some((letter.chars().next()?.into(), glyph))
        })
        .collect();
    if plain.is_empty() {
        return Err(Error::value(format!(
            "{} has none of the piece glyphs {} describes, so no figurine font can be built from it",
            file_name(path),
            profile.identifier
        )));
    }
    let characters: BTreeSet<&str> = letters.keys().map(String::as_str).collect();
    embed(&font, path, data.len(), &plain, characters.into_iter().collect(), family)
}

fn glyph_for(maps: &[CharacterMap], code: u32) -> Option<u16> {
    maps.iter().find_map(|map| map.get(&code).copied())
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn embed(
    font: &Font,
    path: &Path,
    original_bytes: usize,
    characters_to_glyphs: &CharacterMap,
    characters: String,
    family: &str,
) -> Result<EmbeddedFont> {
    let family = match family {
        "" => path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        family => family.into(),
    };
    Ok(EmbeddedFont {
        data: font.subset(characters_to_glyphs)?,
        family,
        basename: file_name(path),
        characters,
        original_bytes,
    })
}

/// The font families this machine has, lower-cased.
pub fn installed_families() -> BTreeSet<String> {
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".into());
    let mut directories = vec![PathBuf::from(windows).join("Fonts")];
    directories.extend(
        [
            "~/AppData/Local/Microsoft/Windows/Fonts",
            "/usr/share/fonts",
            "/usr/local/share/fonts",
            "~/.fonts",
            "~/.local/share/fonts",
            "/Library/Fonts",
            "/System/Library/Fonts",
            "~/Library/Fonts",
        ]
        .map(expand),
    );
    let is_font = |path: &PathBuf| {
        path.extension().is_some_and(|extension| {
            extension.eq_ignore_ascii_case("ttf") || extension.eq_ignore_ascii_case("otf")
        })
    };
    let mut families = BTreeSet::new();
    for path in directories.iter().flat_map(|base| files_below(base)).filter(is_font) {
        // One bad font is not a failure.
        let Ok(data) = std::fs::read(path) else { continue };
        if let Ok(font) = Font::parse(&data) {
            families.extend(font.family_names());
        }
    }
    families
}
