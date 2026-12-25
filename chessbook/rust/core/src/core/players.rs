//! Making one player out of six spellings.
//!
//! `Carlsen, Magnus`, `Carlsen, M.`, `M. Carlsen` and `CARLSEN Magnus` are one
//! person, and an index that lists all four is worse than none. An initial is
//! consistent with a full name; two different full names never merge, and an
//! initial that could be either of two people stays an entry of its own. The
//! outcome does not depend on the order of arrival. Explicit aliases win.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::canonical_combining_class;

use crate::json::{Value, json};
use crate::pystr;

const PLACEHOLDERS: [&str; 6] = ["", "?", "-", "n.n.", "nn", "unknown"];
const TITLES: [&str; 10] = ["gm", "im", "fm", "wgm", "wim", "wfm", "cm", "wcm", "nm", "dr"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerName {
    pub surname: String,
    pub forenames: Vec<String>,
    pub raw: String,
}

impl PlayerName {
    /// `Surname, Forename`, as an index prints it.
    pub fn display(&self) -> String {
        if self.forenames.is_empty() {
            return self.surname.clone();
        }
        format!("{}, {}", self.surname, self.forenames.join(" "))
    }

    /// Identity of a canonical name. On names a registry returns, equal keys
    /// mean the same person.
    pub fn key(&self) -> String {
        let (surname, forenames) = sort_key(self);
        format!("{surname}|{forenames}")
    }

    pub fn is_known(&self) -> bool {
        !self.surname.is_empty()
    }

    /// Whether two spellings could be the same person.
    pub fn is_compatible_with(&self, other: &PlayerName) -> bool {
        fold(&self.surname) == fold(&other.surname)
            && self.forenames.iter().zip(&other.forenames).all(|(mine, theirs)| {
                let (a, b) = (fold(mine), fold(theirs));
                if is_initial(mine) || is_initial(theirs) {
                    a.chars().next() == b.chars().next()
                } else {
                    a == b
                }
            })
    }

    pub fn to_value(&self) -> Value {
        json!({"surname": self.surname, "forenames": self.forenames, "raw": self.raw})
    }
}

/// Parses a name in any of the spellings PGN files use.
pub fn normalise_name(raw: &str) -> PlayerName {
    let text = strip_titles(raw);
    if PLACEHOLDERS.contains(&text.to_lowercase().as_str()) {
        return PlayerName { raw: raw.into(), ..PlayerName::default() };
    }
    let words = pystr::split(&text);
    let (surname, forenames): (String, Vec<&str>) =
        if let Some((surname, rest)) = text.split_once(',') {
            (surname.into(), pystr::split(rest))
        } else {
            let last = words.len() - 1;
            if last == 0 {
                (words[0].into(), Vec::new())
            } else if is_initial(words[last]) && !is_initial(words[0]) {
                // "Van Wely L": surname first, initials trailing.
                let mut start = last;
                while start > 1 && is_initial(words[start - 1]) {
                    start -= 1;
                }
                (words[..start].join(" "), words[start..].to_vec())
            } else if pystr::is_upper(words[0])
                && !is_initial(words[0])
                && !pystr::is_upper(words[last])
            {
                // "CARLSEN Magnus": the shouted word is the surname.
                (words[0].into(), words[1..].to_vec())
            } else {
                (words[last].into(), words[..last].to_vec())
            }
        };
    PlayerName {
        surname: titlecase(pystr::strip(&surname)),
        forenames: forenames.into_iter().map(titlecase).collect(),
        raw: raw.into(),
    }
}

/// By surname, then forenames, with accents folded.
pub fn sort_key(name: &PlayerName) -> (String, String) {
    (fold(&name.surname), fold(&name.forenames.join(" ")))
}

/// Collects the spellings in a book and decides which are one person.
#[derive(Clone, Debug, Default)]
pub struct PlayerRegistry {
    /// Folded spelling to the name it parsed to, or was declared to be.
    seen: HashMap<String, PlayerName>,
    /// Surname and first initial to the distinct names found there, by key.
    groups: IndexMap<String, IndexMap<String, PlayerName>>,
    /// The same, resolved: name key to the person's canonical name.
    resolved: HashMap<String, IndexMap<String, PlayerName>>,
    declared: HashSet<String>,
}

impl PlayerRegistry {
    /// `aliases` pairs each canonical name with its other spellings.
    pub fn new<'a>(aliases: impl IntoIterator<Item = (&'a str, Vec<String>)>) -> PlayerRegistry {
        let mut registry = PlayerRegistry::default();
        for (canonical, spellings) in aliases {
            let parsed = normalise_name(canonical);
            registry.declared.insert(parsed.key());
            registry.file(&parsed);
            registry.seen.insert(fold(canonical), parsed.clone());
            for spelling in spellings {
                registry.seen.insert(fold(&spelling), parsed.clone());
            }
        }
        registry
    }

    /// Registers a spelling and returns its canonical name so far.
    pub fn add(&mut self, raw: &str) -> Option<PlayerName> {
        if !self.seen.contains_key(&fold(raw)) {
            let parsed = normalise_name(raw);
            if !parsed.is_known() {
                return None;
            }
            self.file(&parsed);
            self.seen.insert(fold(raw), parsed);
        }
        self.canonical(raw)
    }

    pub fn canonical(&mut self, raw: &str) -> Option<PlayerName> {
        let parsed = self.seen.get(&fold(raw))?;
        let (group, key) = (group_of(parsed), parsed.key());
        self.resolve(&group).get(&key).cloned()
    }

    pub fn all_names(&mut self) -> Vec<PlayerName> {
        let groups: Vec<String> = self.groups.keys().cloned().collect();
        let mut people = IndexMap::new();
        for group in groups {
            for person in self.resolve(&group).values() {
                people.insert(person.key(), person.clone());
            }
        }
        let mut names: Vec<PlayerName> = people.into_values().collect();
        names.sort_by_cached_key(sort_key);
        names
    }

    fn file(&mut self, name: &PlayerName) {
        let group = group_of(name);
        self.resolved.remove(&group);
        self.groups.entry(group).or_default().entry(name.key()).or_insert_with(|| name.clone());
    }

    /// Decides who is who among names sharing a surname and initial.
    ///
    /// The fullest spellings are placed first, so `Carlsen, Magnus` is what
    /// `Carlsen, M.` merges into. One that fits two people is not guessed.
    fn resolve(&mut self, group: &str) -> &IndexMap<String, PlayerName> {
        if !self.resolved.contains_key(group) {
            let mut names: Vec<_> = self.groups.get(group).into_iter().flatten().collect();
            names.sort_by_cached_key(|(key, name)| {
                let (spelled_out, length) = specificity(name);
                (
                    !self.declared.contains(*key),
                    std::cmp::Reverse(spelled_out),
                    std::cmp::Reverse(length),
                    (*key).clone(),
                )
            });
            let mut people: Vec<PlayerName> = Vec::new();
            let mut resolved = IndexMap::new();
            for (key, name) in names {
                let mut matches = people.iter().filter(|person| name.is_compatible_with(person));
                let person = match (matches.next(), matches.next()) {
                    (Some(person), None) if !self.declared.contains(key) => person.clone(),
                    _ => {
                        people.push(name.clone());
                        name.clone()
                    }
                };
                resolved.insert(key.clone(), person);
            }
            self.resolved.insert(group.to_string(), resolved);
        }
        &self.resolved[group]
    }
}

/// Lower case without accents, for comparison only.
fn fold(text: &str) -> String {
    let bare: String = text.nfkd().filter(|&c| canonical_combining_class(c) == 0).collect();
    pystr::strip(&bare.to_lowercase()).to_string()
}

/// Only names that share this can be the same person.
fn group_of(name: &PlayerName) -> String {
    let initial = name.forenames.first().and_then(|first| fold(first).chars().next());
    format!("{}|{}", fold(&name.surname), initial.map(String::from).unwrap_or_default())
}

/// One letter, with or without a full stop.
fn is_initial(word: &str) -> bool {
    let mut chars = word.strip_suffix('.').unwrap_or(word).chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if pystr::is_alnum(c) && !pystr::is_decimal(c))
}

/// How much a spelling tells us: written-out forenames, then total length.
fn specificity(name: &PlayerName) -> (usize, usize) {
    let spelled_out = name.forenames.iter().filter(|part| !is_initial(part)).count();
    (spelled_out, pystr::len(&name.forenames.join(" ")))
}

fn strip_titles(raw: &str) -> String {
    let spaced = raw.replace(',', " , ");
    let words = pystr::split(&spaced);
    // A word alone before the comma is a surname, even one spelled like a
    // title: "Im, Dongwon".
    let kept: Vec<&str> = words
        .iter()
        .enumerate()
        .filter(|(index, word)| {
            (*index == 0 && words.get(1) == Some(&","))
                || !TITLES.contains(&fold(word).trim_end_matches('.'))
        })
        .map(|(_, word)| *word)
        .collect();
    let rebuilt = kept.join(" ").replace(" , ", ", ");
    pystr::strip(pystr::strip(&rebuilt).trim_matches(',')).to_string()
}

/// `CARLSEN` should not stay shouted, but a word in mixed case -- `McDonald` --
/// is left as written: whoever typed it knew something.
fn titlecase(word: &str) -> String {
    if is_initial(word) {
        format!("{}.", word.to_uppercase().trim_end_matches('.'))
    } else if pystr::is_upper(word) || pystr::is_lower(word) {
        pystr::capitalize(word)
    } else {
        word.into()
    }
}
