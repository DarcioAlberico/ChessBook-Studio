//! Which language a book is in: what it says, and what its letters say.

use std::sync::LazyLock;

use regex::Regex;

use crate::pystr;
use crate::regexes::compile;

/// Scripts that name a language well enough, and the letters of each.
const SCRIPTS: [(&str, char, char); 7] = [
    ("ru", '\u{400}', '\u{4ff}'),
    ("el", '\u{370}', '\u{3ff}'),
    ("he", '\u{590}', '\u{5ff}'),
    ("ar", '\u{600}', '\u{6ff}'),
    ("ja", '\u{3040}', '\u{30ff}'),
    ("zh", '\u{4e00}', '\u{9fff}'),
    ("ko", '\u{ac00}', '\u{d7af}'),
];

static DC_LANGUAGE: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?i)(<dc:language(?:\s[^>]*)?>)([^<]*)(</dc:language>)"));

/// A language guessed from the alphabet of some chapters, or an empty text.
///
/// `dc:language` is often wrong on an imported book, and a wrong source language
/// ruins every request. Only scripts that cannot be mistaken are guessed; Latin
/// letters say nothing.
pub fn from_script(chapters: &[String]) -> &'static str {
    static TAG: LazyLock<Regex> = LazyLock::new(|| compile("<[^>]+>"));
    let mut found = [0usize; SCRIPTS.len()];
    let mut latin = 0;
    for chapter in chapters {
        let mut done = 0;
        let mut count = |prose: &str| {
            for c in prose.chars() {
                if c.is_ascii_alphabetic() || ('\u{c0}'..='\u{24f}').contains(&c) {
                    latin += 1;
                } else if let Some(at) =
                    SCRIPTS.iter().position(|&(_, first, last)| (first..=last).contains(&c))
                {
                    found[at] += 1;
                }
            }
        };
        for tag in TAG.find_iter(chapter) {
            count(&chapter[done..tag.start()]);
            done = tag.end();
        }
        count(&chapter[done..]);
    }
    let most = found.into_iter().max().unwrap_or(0);
    let script = found.iter().position(|&letters| letters == most);
    script.filter(|_| most > latin).map_or("", |at| SCRIPTS[at].0)
}

/// The language the package metadata declares, or an empty text.
pub fn declared(metadata: &str) -> String {
    let found = DC_LANGUAGE.captures(metadata);
    found.map_or_else(String::new, |found| pystr::strip(&found[2]).to_lowercase())
}

/// The metadata with another language declared; `None` when that changes nothing
/// or it declares none.
pub fn declare(metadata: &str, language: &str) -> Option<String> {
    let old = DC_LANGUAGE.captures(metadata)?.get(2)?;
    (old.as_str() != language)
        .then(|| [&metadata[..old.start()], language, &metadata[old.end()..]].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_outweighs_the_metadata_only_when_it_dominates() {
        let of = |text: &str| from_script(&[text.into()]);
        assert_eq!(of("<p class=\"chapter\">Белые начинают Nf3</p>"), "ru");
        assert_eq!(of("<p>White plays Кf3</p>"), "");
        assert_eq!(of("<p>黒の番です</p>"), "ja");
        assert_eq!(of("<p>ab да</p>"), "");
        assert_eq!(of(""), "");
        assert_eq!(
            from_script(&["<p>long latin text</p>".into(), "Ладья и король Ладья".into()]),
            "ru"
        );
    }

    #[test]
    fn the_declared_language_is_read_and_changed() {
        let metadata =
            "<metadata><DC:Language id=\"l\"> En </DC:Language>\n<dc:language>ru</dc:language>";
        assert_eq!(declared(metadata), "en");
        let changed = declare(metadata, "pt").unwrap();
        assert_eq!(changed, metadata.replace(" En ", "pt"));
        assert_eq!(declare(&changed, "pt"), None);
        assert_eq!((declared("<x/>"), declare("<x/>", "pt")), (String::new(), None));
    }
}
