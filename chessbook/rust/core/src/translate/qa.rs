//! Quality warnings for a translated chess comment.
//!
//! None of this corrects anything. Each heuristic compares the original with
//! its translation and gives a sentence that leads a reviewer to the line.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use super::glossary::{Rule, scope_matches, untranslated_terms};
use super::literal::{Haystack, Needle};
use super::similarity;
use crate::pystr;
use crate::regexes::compile;

/// Below this many characters, size ratios say nothing: a six-character
/// original makes every translation "too long".
const PROPORTION_MINIMUM_LENGTH: usize = 40;

/// A translation this like its original is not one: the service gave up and
/// returned what it got.
const NEAR_EQUALITY_RATIO: f64 = 0.95;

/// How many items a warning names before it becomes a count.
const SAMPLE_LIMIT: usize = 3;

static NAG: LazyLock<Regex> = LazyLock::new(|| compile(r"\$\d+"));

/// Evaluation symbols of more than one character, and the single ones no
/// sentence uses. A lone `!` or `?` is punctuation, and translation may well
/// gain or lose it.
pub const EVAL_SYMBOLS: [&str; 16] =
    ["!!", "??", "!?", "?!", "+-", "-+", "+/-", "-/+", "+/=", "=/+", "∞", "⩲", "⩱", "±", "∓", "⨀"];

/// A term of the original, a form that is suspect in the translation, and the
/// target language.
///
/// Both together make the warning specific: "ritmo" is an ordinary word, and
/// suspect only when the original said "tempo". The first group survived being
/// run against thousands of real book translations and *read*. Candidates that
/// mostly flagged correct sentences were left out: a gap is better than a
/// wrong warning. "White" and "Black" left in English are the seed glossary's.
pub const SUSPECT_TERMS: [(&str, &str, &str); 20] = [
    ("check", "cheque", "pt"),
    ("file", "arquivo", "pt"),
    ("tempo", "ritmo", "pt"),
    ("tempo", "andamento", "pt"),
    ("piece", "pedaço", "pt"),
    ("piece", "pedaco", "pt"),
    ("pin", "alfinete", "pt"),
    ("square", "quadrado", "pt"),
    ("sound", "som", "pt"),
    ("back rank", "classificação", "pt"),
    ("back rank", "classificacao", "pt"),
    ("castle", "castelo", "pt"),
    // Not measured on a corpus, but none has a legitimate reading.
    ("exchange sacrifice", "troca", "pt"),
    ("mate", "companheiro", "pt"),
    ("mate", "parceiro", "pt"),
    ("draw", "desenh", "pt"),
    ("draw", "sorteio", "pt"),
    // Seen on the first live run against the service (2026-09-18).
    ("knight", "cavaleiro", "pt"),
    ("resign", "renunci", "pt"),
    ("move", "mudança", "pt"),
];

/// `(term, suspect form)` pairs found on both sides, for this language pair.
///
/// Without a target language nothing applies: the Portuguese list run on an
/// Italian translation would flag mistakes that are not there.
pub fn suspect_terms(
    original: &str,
    translated: &str,
    source: &str,
    target: &str,
) -> Vec<(&'static str, &'static str)> {
    if original.is_empty() || translated.is_empty() || target.is_empty() {
        return Vec::new();
    }
    let (original, translated) = (Haystack::new(original), Haystack::new(translated));
    SUSPECT_TERMS
        .into_iter()
        .filter(|(term, suspect, scope)| {
            // The English term takes a plural and nothing more: with a free
            // suffix "tempo" would hit "temporary". The suspect form is
            // inflected in gender and number, so it takes any ending.
            scope_matches(scope, source, target)
                && original.has_noun(&Needle::new(term))
                && translated.has_stem(&Needle::new(suspect))
        })
        .map(|(term, suspect, _)| (term, suspect))
        .collect()
}

/// The evaluation symbols of a text with their counts, longest symbols first
/// so that `+/-` is not taken for `+/` and `-`.
pub fn eval_symbols(text: &str) -> Vec<(&'static str, usize)> {
    let mut symbols = EVAL_SYMBOLS;
    symbols.sort_by_key(|symbol| std::cmp::Reverse(pystr::len(symbol)));
    let mut remaining = text.to_string();
    let mut found = Vec::new();
    for symbol in symbols {
        let count = remaining.matches(symbol).count();
        if count > 0 {
            found.push((symbol, count));
            remaining = remaining.replace(symbol, " ");
        }
    }
    found
}

type Counts<'a> = BTreeMap<&'a str, usize>;

fn sample(items: &[impl AsRef<str>]) -> String {
    let named: Vec<&str> = items.iter().take(SAMPLE_LIMIT).map(AsRef::as_ref).collect();
    let named = named.join(", ");
    match items.len().checked_sub(SAMPLE_LIMIT) {
        Some(more @ 1..) => format!("{named} (+{more})"),
        _ => named,
    }
}

fn count_warnings(name: &str, original: &Counts, translated: &Counts, warnings: &mut Vec<String>) {
    let beyond = |left: &Counts, right: &Counts| -> Vec<String> {
        left.iter()
            .flat_map(|(item, count)| {
                let more = count.saturating_sub(right.get(item).copied().unwrap_or(0));
                std::iter::repeat_n(item.to_string(), more)
            })
            .collect()
    };
    let missing = beyond(original, translated);
    if !missing.is_empty() {
        warnings.push(format!("{name} do original ausente na tradução: {}", sample(&missing)));
    }
    let extra = beyond(translated, original);
    if !extra.is_empty() {
        warnings.push(format!("{name} na tradução que não está no original: {}", sample(&extra)));
    }
}

fn nags(text: &str) -> Counts<'_> {
    let mut counts = Counts::new();
    for nag in NAG.find_iter(text) {
        *counts.entry(nag.as_str()).or_default() += 1;
    }
    counts
}

/// The warnings for one translation, or none.
///
/// `suggestions` are glossary rules already filtered to the language pair; one
/// whose pattern is still in the translation was left in English.
pub fn quality_warnings(
    original: &str,
    translated: &str,
    source: &str,
    target: &str,
    suggestions: &[Rule],
) -> Vec<String> {
    let (original, translated) = (pystr::strip(original), pystr::strip(translated));
    if translated.is_empty() {
        return if original.is_empty() { vec![] } else { vec!["Tradução vazia.".into()] };
    }
    let mut warnings: Vec<String> = Vec::new();
    let same = unicase::eq(original, translated);
    if same {
        warnings.push("Tradução igual ao original.".into());
    }
    if translated.contains(['{', '}']) {
        warnings.push("Contém chaves { } que quebram o comentário PGN.".into());
    }

    let length = pystr::len(original);
    if length >= PROPORTION_MINIMUM_LENGTH {
        let (length, size) = (length as f64, pystr::len(translated) as f64);
        if size < length * 0.35 {
            warnings.push("Tradução muito curta em relação ao original.".into());
        } else if size > length * 2.5 {
            warnings.push("Tradução muito longa em relação ao original.".into());
        }
        if !same && similarity::alike(original, translated, NEAR_EQUALITY_RATIO) {
            warnings.push("Tradução quase idêntica ao original.".into());
        }
    }

    count_warnings("NAG", &nags(original), &nags(translated), &mut warnings);
    let symbols = |text| Counts::from_iter(eval_symbols(text));
    count_warnings("Símbolo de avaliação", &symbols(original), &symbols(translated), &mut warnings);

    if original.contains('\u{fffd}') || translated.contains('\u{fffd}') {
        warnings.push("Contém U+FFFD: bytes perdidos na leitura do arquivo de origem.".into());
    }
    if translated.contains("|||") {
        warnings.push("Contém o separador de lote (|||): sinal de desalinhamento.".into());
    }
    for (term, suspect) in suspect_terms(original, translated, source, target) {
        warnings.push(format!("Terminologia: '{term}' no original e '{suspect}' na tradução."));
    }

    let left: Vec<String> = untranslated_terms(translated, suggestions)
        .into_iter()
        .map(|index| &suggestions[index])
        .filter(|rule| rule.pattern.to_lowercase() != rule.replacement.to_lowercase())
        .map(|rule| format!("'{}' → '{}'", rule.pattern, rule.replacement))
        .collect();
    if !left.is_empty() {
        warnings.push(format!("Sugestão do glossário: {}", sample(&left)));
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_translation_is_told_from_a_good_one() {
        let warn = |original, translated| quality_warnings(original, translated, "en", "pt", &[]);
        assert!(warn("After Rf6!? a check. +/-", "Depois de Rf6!? um xeque. +/-").is_empty());
        assert_eq!(warn("Text", " "), ["Tradução vazia."]);
        assert_eq!(warn("Straße", "STRASSE"), ["Tradução igual ao original."]);
        assert_eq!(
            warn("Rf6!? $1 wins +-", "Rf6 $1 $2 ganha"),
            [
                "NAG na tradução que não está no original: $2",
                "Símbolo de avaliação do original ausente na tradução: !?, +-",
            ]
        );
        assert_eq!(
            warn("Checks on a file", "Cheques numa coluna"),
            ["Terminologia: 'check' no original e 'cheque' na tradução."]
        );
    }
}
