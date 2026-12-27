//! The dictionaries that tell how words are spelled, in the files of Hunspell.

use std::io::{Cursor, Read};

use encoding_rs::{Encoding, UTF_8};
use spellbook::Dictionary;

/// The most that is offered for a word.
const SUGGESTIONS: usize = 10;

pub struct Lexicon {
    dictionary: Dictionary,
    joints: String,
}

/// What a line of the rules says after `key`.
fn said<'a>(rules: &'a str, key: &str) -> Option<&'a str> {
    let mut lines = rules.lines();
    lines.find_map(|line| Some(line.strip_prefix(key)?.strip_prefix([' ', '\t'])?.trim()))
}

fn encoding(rules: &[u8]) -> &'static Encoding {
    let rules = String::from_utf8_lossy(rules);
    let name = said(&rules, "SET").unwrap_or("ISO8859-1").to_lowercase();
    // As Hunspell calls some of them.
    let name = match name.strip_prefix("microsoft-cp") {
        Some(page) => format!("windows-{page}"),
        None => name.replace("iso8859", "iso-8859"),
    };
    Encoding::for_label(name.as_bytes()).unwrap_or(UTF_8)
}

/// How a dictionary has a word: without what only tells where to cut it, and
/// with the apostrophe of a keyboard.
fn plain(word: &str) -> String {
    word.replace('\u{AD}', "").replace('\u{2019}', "'")
}

impl Lexicon {
    /// Reads the rules (`.aff`) and the words (`.dic`), or says why they are
    /// none.
    pub fn new(rules: &[u8], words: &[u8]) -> Result<Lexicon, String> {
        let encoding = encoding(rules);
        let (rules, _, _) = encoding.decode(rules);
        let (words, _, _) = encoding.decode(words);
        let dictionary = Dictionary::new(&rules, &words).map_err(|error| error.to_string())?;
        let joints = said(&rules, "WORDCHARS").unwrap_or_default().to_string();
        Ok(Lexicon { dictionary, joints })
    }

    /// Has these words be known as they are.
    pub fn add<'a>(&mut self, words: impl Iterator<Item = &'a str>) {
        for word in words.map(str::trim).filter(|word| !word.is_empty()) {
            // One whose rules cannot be read is none.
            let _ = self.dictionary.add(word);
        }
    }

    /// What there is inside words besides letters.
    pub fn joints(&self) -> &str {
        &self.joints
    }

    pub fn has(&self, word: &str) -> bool {
        let word = plain(word);
        // The dot of an abbreviation may be the one of the sentence.
        self.dictionary.check(&word)
            || word.strip_suffix('.').is_some_and(|word| self.dictionary.check(word))
    }

    /// What may have been meant by a word that is not here, the likeliest
    /// first.
    pub fn suggest(&self, word: &str) -> Vec<String> {
        let mut suggestions = Vec::new();
        let bare = plain(word);
        let bare = bare.strip_suffix('.').unwrap_or(&bare);
        self.dictionary.suggest(bare, &mut suggestions);
        suggestions.truncate(SUGGESTIONS);
        if word.ends_with('.') {
            for suggestion in suggestions.iter_mut().filter(|it| !it.ends_with('.')) {
                suggestion.push('.');
            }
        }
        if word.contains('\u{2019}') {
            for suggestion in &mut suggestions {
                *suggestion = suggestion.replace('\'', "\u{2019}");
            }
        }
        suggestions
    }
}

/// The files of a dictionary, as [`Lexicon::new`] takes them.
#[derive(Debug, PartialEq, Eq)]
pub struct Packed {
    /// Such as `pt_BR`.
    pub name: String,
    pub rules: Vec<u8>,
    pub words: Vec<u8>,
}

/// The dictionaries in a package of an office suite (`.oxt`).
pub fn packed_lexicons(package: &[u8]) -> Result<Vec<Packed>, String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(package)).map_err(|error| error.to_string())?;
    let names: Vec<String> =
        archive.file_names().filter_map(|name| Some(name.ok()?.into_owned())).collect();
    let mut read = |name: &str| -> Result<Vec<u8>, String> {
        let mut data = Vec::new();
        let mut file = archive.by_name(name).map_err(|error| error.to_string())?;
        file.read_to_end(&mut data).map_err(|error| error.to_string())?;
        Ok(data)
    };
    let mut found = Vec::new();
    for words in &names {
        let Some(base) = words.strip_suffix(".dic") else { continue };
        let rules = format!("{base}.aff");
        // The one that only tells how words are hyphenated has no rules.
        if names.contains(&rules) {
            let name = crate::path::name(base).to_string();
            found.push(Packed { name, rules: read(&rules)?, words: read(words)? });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "SET UTF-8\nWORDCHARS -.\nTRY aeo\nSFX S Y 1\nSFX S 0 s .\n";

    #[test]
    fn a_word_is_known_in_the_forms_its_rules_give() {
        let lexicon = Lexicon::new(RULES.as_bytes(), "3\npeão/S\ncavalo/S\nd'água".as_bytes());
        let lexicon = lexicon.unwrap();
        for (word, is_there) in [
            ("peão", true),
            ("peãos", true),
            ("Peão", true),
            ("CAVALOS", true),
            ("cavalo.", true),
            ("ca\u{AD}valo", true),
            ("d\u{2019}água", true),
            ("cavallo", false),
        ] {
            assert_eq!(lexicon.has(word), is_there, "{word}");
        }
        assert_eq!(lexicon.suggest("cavallo")[0], "cavalo");
        assert_eq!(lexicon.suggest("cavallo.")[0], "cavalo.");
        assert_eq!(lexicon.joints(), "-.");
    }

    #[test]
    fn the_letters_are_read_as_the_rules_say() {
        let rules = b"SET ISO8859-1\n";
        let lexicon = Lexicon::new(rules, b"1\npe\xE3o\n").unwrap();
        assert!(lexicon.has("peão"));
        let rules = b"SET microsoft-cp1251\n";
        assert!(Lexicon::new(rules, b"1\n\xE4\xE0\n").unwrap().has("да"));
    }

    #[test]
    fn a_package_has_its_dictionaries_and_not_its_hyphenation() {
        let mut package = Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(&mut package);
        let files = [("d/pt_BR.aff", RULES), ("d/pt_BR.dic", "1\num"), ("hyph_pt_BR.dic", "x")];
        for (name, data) in files {
            writer.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut writer, data.as_bytes()).unwrap();
        }
        writer.finish().unwrap();
        let found = packed_lexicons(&package.into_inner()).unwrap();
        let words = b"1\num".to_vec();
        assert_eq!(found, [Packed { name: "pt_BR".into(), rules: RULES.into(), words }]);
        assert!(packed_lexicons(b"nada").is_err());
    }
}
