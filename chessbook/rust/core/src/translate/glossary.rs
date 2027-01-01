//! Substitution rules that shape a comment before and after translation.
//!
//! A service knows the language and not the game: it turns a *check* into a
//! bank *cheque*. A glossary is where the translator's own terminology lives.
//!
//! The order of application comes from the rules, not from the file: higher
//! priority first, then the longer pattern, then file order. Text a rule has
//! replaced is frozen, so two rules cannot undo each other.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::ops::Range;

use super::literal::{Haystack, Needle};
pub use super::seed::seed_rules;
use crate::json::{self, Get, Value, json};
use crate::pystr;

/// In a pattern, stands for each of the 64 squares.
pub const SQUARE_PLACEHOLDER: &str = "@casa@";
const SCOPE_ALL: &str = "*";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Applied to the original before it is sent.
    Cleanup,
    /// Applied to the translation as it comes back.
    Automatic,
    /// Never applied; reported when its pattern is still in the translation.
    Suggestion,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Cleanup => "cleanup",
            Kind::Automatic => "automatic",
            Kind::Suggestion => "suggestion",
        }
    }

    /// Reads a kind as people spell it in a hand-edited file.
    ///
    /// `automatico` without the accent is the easiest mistake to make, and
    /// turning it into a suggestion would stop the rule without a warning.
    pub fn from_name(name: &str) -> Kind {
        match pystr::strip(name).to_lowercase().as_str() {
            "cleanup" | "clean" | "limpeza" | "limpar" => Kind::Cleanup,
            "automatic" | "auto" | "automatica" | "automática" | "automatico" | "automático" => {
                Kind::Automatic
            }
            _ => Kind::Suggestion,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub pattern: String,
    pub replacement: String,
    pub kind: Kind,
    pub priority: i64,
    /// The *target* language (`pt`), a direction (`en>pt`), or `*` or nothing
    /// for every language.
    pub scope: String,
}

impl Rule {
    pub fn to_value(&self) -> Value {
        json!({
            "pattern": self.pattern,
            "replacement": self.replacement,
            "kind": self.kind.name(),
            "priority": self.priority,
            "scope": self.scope,
        })
    }

    pub fn from_value(data: &Value) -> Rule {
        Rule {
            pattern: data.text("pattern"),
            replacement: data.text("replacement"),
            kind: Kind::from_name(&data.text("kind")),
            priority: data.integer("priority", 0),
            scope: data.text("scope"),
        }
    }

    /// A rule from the two to five fields of a glossary file's entry.
    ///
    /// `None` for a malformed one: a bad line must not take the other
    /// thousand with it.
    pub fn from_entry(entry: &Value, default_scope: &str) -> Option<Rule> {
        let fields = entry.as_array().filter(|fields| (2..=5).contains(&fields.len()))?;
        let field = |index: usize| fields.get(index).filter(|field| !field.is_null());
        let pattern = field(0).filter(|field| json::truthy(field)).map(json::text_of)?;
        let kind = field(2).filter(|field| json::truthy(field)).map(json::text_of);
        Some(Rule {
            pattern,
            replacement: field(1).map(json::text_of).unwrap_or_default(),
            kind: kind.map_or(Kind::Suggestion, |name| Kind::from_name(&name)),
            priority: field(3).and_then(json::integer_of).unwrap_or(0),
            scope: field(4).map_or_else(
                || default_scope.to_string(),
                |scope| pystr::strip(&json::text_of(scope)).to_string(),
            ),
        })
    }

    /// The rule itself, or the 64 rules a pattern with `@casa@` stands for.
    pub fn expand_squares(self) -> Vec<Rule> {
        if !self.pattern.contains(SQUARE_PLACEHOLDER) {
            return vec![self];
        }
        let squares = ('a'..='h').flat_map(|file| (1..=8).map(move |rank| format!("{file}{rank}")));
        squares
            .map(|square| Rule {
                pattern: self.pattern.replace(SQUARE_PLACEHOLDER, &square),
                replacement: self.replacement.replace(SQUARE_PLACEHOLDER, &square),
                ..self.clone()
            })
            .collect()
    }
}

pub fn rules_from(values: &[Value]) -> Vec<Rule> {
    values.iter().map(Rule::from_value).collect()
}

/// Writes a rule as the file format reads it: a Python tuple, with only the
/// fields that say something.
pub fn format_rule(rule: &Rule, default_scope: &str) -> String {
    let scoped = rule.scope != default_scope;
    let mut fields = vec![pystr::repr(&rule.pattern), pystr::repr(&rule.replacement)];
    if rule.kind != Kind::Suggestion || rule.priority != 0 || scoped {
        fields.push(pystr::repr(rule.kind.name()));
    }
    if rule.priority != 0 || scoped {
        fields.push(rule.priority.to_string());
    }
    if scoped {
        fields.push(pystr::repr(&rule.scope));
    }
    format!("({})", fields.join(", "))
}

/// Writes rules as a whole file.
pub fn format_rules(rules: &[Rule], default_scope: &str) -> String {
    let mut lines = Vec::with_capacity(rules.len() + 3);
    if !default_scope.is_empty() {
        lines.push(format!("escopo = {}\n", pystr::repr(default_scope)));
    }
    lines.push("substituicoes = [".into());
    for rule in rules {
        lines.push(format!("    {},", format_rule(rule, default_scope)));
    }
    lines.push("]\n".into());
    lines.join("\n")
}

fn normalise_language(code: &str) -> String {
    pystr::strip(code).to_lowercase().replace('_', "-")
}

/// Region tags are ignored: `pt` covers `pt-br`.
fn same_language(a: &str, b: &str) -> bool {
    a.split('-').next() == b.split('-').next()
}

/// Whether a rule with this scope applies to a pair of languages.
///
/// An unknown (empty) language matches: a caller that does not know it is a
/// tool that wants to see everything, not one that wants nothing.
pub fn scope_matches(scope: &str, source: &str, target: &str) -> bool {
    let scope = normalise_language(scope);
    let matches = |wanted: &str, actual: &str| {
        let actual = normalise_language(actual);
        wanted.is_empty() || actual.is_empty() || same_language(wanted, &actual)
    };
    match scope.split_once('>') {
        _ if scope == SCOPE_ALL => true,
        Some((from, to)) => {
            matches(pystr::strip(from), source) && matches(pystr::strip(to), target)
        }
        None => matches(&scope, target),
    }
}

/// Which seed rules the user's leave standing, by index.
///
/// A user rule with the same pattern and an overlapping scope wins: what the
/// translator wrote is theirs, and a shipped guess must never override it.
pub fn seeds_kept(user: &[Rule], seed: &[Rule]) -> Vec<usize> {
    let taken: HashSet<_> =
        user.iter().map(|rule| (rule.pattern.as_str(), normalise_language(&rule.scope))).collect();
    let unscoped: HashSet<&str> = user
        .iter()
        .filter(|rule| rule.scope.is_empty() || rule.scope == SCOPE_ALL)
        .map(|rule| rule.pattern.as_str())
        .collect();
    let overridden = |rule: &Rule| {
        let pattern = rule.pattern.as_str();
        unscoped.contains(pattern) || taken.contains(&(pattern, normalise_language(&rule.scope)))
    };
    (0..seed.len()).filter(|&index| !overridden(&seed[index])).collect()
}

/// The user's rules, and the seeds they leave room for.
pub fn with_seeds(mut user: Vec<Rule>) -> Vec<Rule> {
    let seed: Vec<Rule> = seed_rules().collect();
    let kept = seeds_kept(&user, &seed);
    user.extend(kept.into_iter().map(|index| seed[index].clone()));
    user
}

/// The rules of one kind that apply to a language pair, expanded.
pub fn rules_for(
    rules: impl IntoIterator<Item = Rule>,
    kind: Kind,
    source: &str,
    target: &str,
) -> Vec<Rule> {
    rules
        .into_iter()
        .filter(|rule| rule.kind == kind && scope_matches(&rule.scope, source, target))
        .flat_map(Rule::expand_squares)
        .collect()
}

/// Disjoint, ordered spans, in characters, where `pattern` is a whole word.
///
/// A pattern that starts or ends in a word character must not match inside
/// another word; one that ends in punctuation may sit against anything.
pub fn find_matches(text: &str, pattern: &str) -> Vec<Range<usize>> {
    let text = Haystack::new(text);
    text.find_words(&Needle::new(pattern), 0..text.chars.len())
}

/// The rules whose pattern is in `text`.
pub fn matching<'r>(text: &str, rules: &'r [Rule]) -> Vec<&'r Rule> {
    let text = Haystack::new(text);
    let whole = 0..text.chars.len();
    let is_there =
        |rule: &&Rule| !text.find_words(&Needle::new(&rule.pattern), whole.clone()).is_empty();
    rules.iter().filter(is_there).collect()
}

/// Carries the case of what was matched over to its replacement.
pub fn match_case(matched: &str, replacement: &str) -> String {
    let letters: Vec<char> = matched.chars().filter(|&c| pystr::is_alpha(c)).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return replacement.to_uppercase();
    }
    let mut rest = replacement.chars();
    match rest.next().filter(|_| letters.first().is_some_and(|c| c.is_uppercase())) {
        Some(first) => first.to_uppercase().chain(rest).collect(),
        None => replacement.into(),
    }
}

/// Most specific first: priority, then pattern length, then file order.
pub fn order_rules(rules: &[Rule]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..rules.len()).collect();
    order.sort_by_key(|&index| {
        let rule = &rules[index];
        (Reverse(rule.priority), Reverse(pystr::len(&rule.pattern)))
    });
    order
}

/// A stretch of text no rule has touched, or what a rule put in its place.
enum Segment {
    Open(Range<usize>),
    Frozen(String),
}

/// Applies every rule once, most specific first, freezing what it replaced.
pub fn apply_rules(text: &str, rules: &[Rule]) -> String {
    if text.is_empty() || rules.is_empty() {
        return text.into();
    }
    let text = Haystack::new(text);
    let mut segments = vec![Segment::Open(0..text.chars.len())];
    for index in order_rules(rules) {
        let rule = &rules[index];
        let needle = Needle::new(&rule.pattern);
        let mut updated = Vec::with_capacity(segments.len());
        for segment in segments {
            let Segment::Open(range) = segment else {
                updated.push(segment);
                continue;
            };
            let mut done = range.start;
            for found in text.find_words(&needle, range.clone()) {
                let matched: String = text.chars[found.clone()].iter().collect();
                updated.push(Segment::Open(done..found.start));
                updated.push(Segment::Frozen(match_case(&matched, &rule.replacement)));
                done = found.end;
            }
            updated.push(Segment::Open(done..range.end));
        }
        updated.retain(|segment| !matches!(segment, Segment::Open(range) if range.is_empty()));
        segments = updated;
    }
    segments
        .into_iter()
        .map(|segment| match segment {
            Segment::Open(range) => text.chars[range].iter().collect(),
            Segment::Frozen(text) => text,
        })
        .collect()
}

/// The rules whose English pattern is still visible in `translated`, by index:
/// the most common failure of a service on chess prose is to leave the term
/// as it found it.
pub fn untranslated_terms(translated: &str, rules: &[Rule]) -> Vec<usize> {
    let text = Haystack::new(translated);
    let visible =
        |rule: &Rule| !text.find_words(&Needle::new(&rule.pattern), 0..text.chars.len()).is_empty();
    order_rules(rules).into_iter().filter(|&index| visible(&rules[index])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(pattern: &str, replacement: &str) -> Rule {
        Rule {
            pattern: pattern.into(),
            replacement: replacement.into(),
            kind: Kind::Automatic,
            priority: 0,
            scope: String::new(),
        }
    }

    #[test]
    fn a_replacement_is_frozen() {
        let rules = [
            rule("brancas está", "brancas estão"),
            rule("Rei das brancas estão", "Rei das brancas está"),
        ];
        assert_eq!(
            apply_rules("O Rei das brancas estão bem; as brancas está", &rules),
            "O Rei das brancas está bem; as brancas estão"
        );
    }

    #[test]
    fn the_case_of_the_match_is_kept() {
        for (matched, expected) in [
            ("rook", "torre"),
            ("Rook", "Torre"),
            ("ROOK", "TORRE"),
            ("R", "Torre"),
            ("1", "torre"),
        ] {
            assert_eq!(match_case(matched, "torre"), expected);
        }
    }

    #[test]
    fn a_scope_is_a_target_or_a_direction() {
        assert!(scope_matches("pt", "en", "pt-BR") && scope_matches("en>pt", "", "pt"));
        assert!(!scope_matches("pt", "en", "it") && !scope_matches("en>pt", "ru", "pt"));
        assert!(scope_matches("", "en", "it") && scope_matches("*", "en", "it"));
    }

    #[test]
    fn an_entry_says_only_what_it_has_to() {
        let entry = |value: Value| Rule::from_entry(&value, "pt");
        assert_eq!(entry(json!(["(D)", "", "limpeza"])).map(|rule| rule.kind), Some(Kind::Cleanup));
        assert_eq!(entry(json!(["", "x"])), None);
        assert_eq!(entry(json!(["only"])), None);
        let full = entry(json!(["×", "x", "auto", 1, "*"])).unwrap();
        assert_eq!(
            format_rules(&[full], "pt"),
            "escopo = 'pt'\n\nsubstituicoes = [\n    ('×', 'x', 'automatic', 1, '*'),\n]\n"
        );
    }
}
