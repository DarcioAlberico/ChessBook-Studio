//! The indexes a chess book is expected to have.
//!
//! * Players are listed `Surname, Forename`, sorted with accents folded, so that
//!   Löwenthal files under L.
//! * A player's games as White are set in roman and as Black in italic; the
//!   distinction is in the classes, not in the markup.
//! * Openings group by ECO letter, since that is how a reader scans them.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use indexmap::IndexMap;

use super::cache::GameFacts;
use super::{document, present};
use crate::board::Board;
use crate::core::eco::eco_letter_name;
use crate::core::endgame::FAMILY_NAMES;
use crate::core::game::Game;
use crate::core::players::{PlayerRegistry, sort_key};
use crate::core::themes::{THEMES, ThemeTag, theme_name};
use crate::error::{Error, Result};
use crate::json::{Get, Value, json, text_of};
use crate::polyglot::zobrist_hash;
use crate::pystr;
use crate::render::xmltext::xml_escape;

pub const INDEX_KINDS: [&str; 6] =
    ["players", "openings", "games", "endgames", "themes", "positions"];

/// The colour a player had. Entries that are not about a player use White.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Black,
    White,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::Black => "black",
            Role::White => "white",
        }
    }
}

/// Games by number, counted from one.
type References = Vec<(usize, Role)>;

/// One line of an index, or the heading of a group of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IndexEntry {
    pub label: String,
    pub references: References,
    pub sort_on: Vec<Value>,
    pub is_heading: bool,
    /// `data-*` attributes, by name. They make the index readable to a program:
    /// a position carries its FEN and its key.
    pub data: BTreeMap<String, String>,
}

impl IndexEntry {
    fn new(label: impl Into<String>, references: References, sort_on: Value) -> IndexEntry {
        let sort_on = match sort_on {
            Value::Array(parts) => parts,
            part => vec![part],
        };
        IndexEntry { label: label.into(), references, sort_on, ..IndexEntry::default() }
    }

    fn heading(label: impl Into<String>, sort_on: Value) -> IndexEntry {
        IndexEntry { is_heading: true, ..IndexEntry::new(label, Vec::new(), sort_on) }
    }

    fn with(mut self, data: impl IntoIterator<Item = (&'static str, String)>) -> IndexEntry {
        self.data.extend(data.into_iter().map(|(name, value)| (name.to_string(), value)));
        self
    }

    pub fn to_value(&self) -> Value {
        let references: Vec<Value> =
            self.references.iter().map(|(number, role)| json!([number, role.name()])).collect();
        json!({
            "label": self.label,
            "references": references,
            "sort_on": self.sort_on,
            "is_heading": self.is_heading,
            "data": self.data,
        })
    }

    pub fn from_value(data: &Value) -> IndexEntry {
        let reference = |pair: &Value| {
            let role = if pair.get(1)?.as_str()? == "black" { Role::Black } else { Role::White };
            Some((usize::try_from(pair.get(0)?.as_u64()?).ok()?, role))
        };
        IndexEntry {
            label: data.text("label"),
            references: data.list("references").iter().filter_map(reference).collect(),
            sort_on: data.list("sort_on").to_vec(),
            is_heading: data.flag("is_heading"),
            data: data.entries("data").iter().map(|(k, v)| (k.clone(), text_of(v))).collect(),
        }
    }

    pub fn to_html(&self, href_for: &dyn Fn(usize) -> String) -> String {
        let data: String = self
            .data
            .iter()
            .map(|(name, value)| format!(r#" data-{name}="{}""#, xml_escape(value)))
            .collect();
        let name = format!(r#"<span class="cb-index-name">{}</span>"#, xml_escape(&self.label));
        if self.is_heading {
            return format!(r#"<p class="cb-index-entry cb-index-heading"{data}>{name}</p>"#);
        }
        let links: Vec<String> = self
            .references
            .iter()
            .map(|(number, role)| {
                let (role, href) = (role.name(), xml_escape(&href_for(*number)));
                format!(r#"<a class="cb-ref cb-ref-{role}" href="{href}">{number}</a>"#)
            })
            .collect();
        let links = links.join(" ");
        format!(
            r#"<p class="cb-index-entry"{data}>{name}<span class="cb-index-refs">{links}</span></p>"#
        )
    }
}

/// Other spellings of players' names, by the name the book prints.
pub type Aliases = IndexMap<String, Vec<String>>;

/// The entries of one index.
///
/// `facts`, parallel to `games`, are what the builder already found out about
/// them; without them they are found out here, to the same result.
pub fn entries(
    kind: &str,
    games: &[Game],
    aliases: &Aliases,
    derive_themes: bool,
    facts: Option<&[GameFacts]>,
) -> Result<Vec<IndexEntry>> {
    if !INDEX_KINDS.contains(&kind) {
        let known = INDEX_KINDS.join(", ");
        let kind = pystr::repr(kind);
        return Err(Error::value(format!("unknown index {kind}; expected one of {known}")));
    }
    if facts.is_some_and(|facts| facts.len() != games.len()) {
        return Err(Error::value("facts must be parallel to games"));
    }
    match kind {
        "players" => return Ok(players(games, aliases)),
        "games" => return Ok(games_in_order(games)),
        "positions" => return Ok(positions(games)),
        _ => {}
    }
    let derived: Vec<GameFacts>;
    let facts = match facts {
        Some(facts) => facts,
        None => {
            derived = games.iter().map(GameFacts::derive).collect();
            &derived
        }
    };
    Ok(match kind {
        "openings" => openings(games, facts),
        "endgames" => endgames(facts),
        _ => themes(facts, derive_themes),
    })
}

/// An index as a document. An empty title gives the usual one.
pub fn page(
    kind: &str,
    title: &str,
    entries: &[IndexEntry],
    href_for: &dyn Fn(usize) -> String,
) -> String {
    let usual = format!("Index of {}", pystr::capitalize(kind));
    let title = if title.is_empty() { &usual } else { title };
    let entries: Vec<String> = entries.iter().map(|entry| entry.to_html(href_for)).collect();
    let body = format!(
        "<nav class=\"cb-index cb-index-{kind}\" epub:type=\"index\">\n\
         <h1 class=\"cb-index-title\">{}</h1>\n{}\n</nav>",
        xml_escape(title),
        entries.join("\n")
    );
    document(r#" xmlns:epub="http://www.idpf.org/2007/ops""#, title, &body)
}

pub fn default_href(number: usize) -> String {
    format!("../Text/game_{number:04}.xhtml#game-{number:03}")
}

fn numbered<T>(items: &[T]) -> impl Iterator<Item = (usize, &T)> {
    items.iter().enumerate().map(|(index, item)| (index + 1, item))
}

fn sorted(mut references: References) -> References {
    references.sort_unstable();
    references
}

/// One entry per player, with the games they played and with which colour.
fn players(games: &[Game], aliases: &Aliases) -> Vec<IndexEntry> {
    let aliases = aliases.iter().map(|(name, spellings)| (name.as_str(), spellings.clone()));
    let mut registry = PlayerRegistry::new(aliases);
    let sides = |game: &'_ Game| {
        [
            (game.header("White").to_string(), Role::White),
            (game.header("Black").into(), Role::Black),
        ]
    };
    for (name, _) in games.iter().flat_map(sides) {
        registry.add(&name);
    }
    let mut collected = IndexMap::new();
    for (number, game) in numbered(games) {
        for (raw, role) in sides(game) {
            if let Some(name) = registry.canonical(&raw) {
                let entry = collected.entry(name.key()).or_insert_with(|| (name, Vec::new()));
                entry.1.push((number, role));
            }
        }
    }
    let mut people: Vec<_> = collected.into_values().collect();
    people.sort_by_cached_key(|(name, _)| sort_key(name));
    people
        .into_iter()
        .map(|(name, references)| {
            let (surname, forenames) = sort_key(&name);
            IndexEntry::new(name.display(), sorted(references), json!([surname, forenames]))
        })
        .collect()
}

/// One entry per ECO code, under the five volumes. Games that could not be
/// classified come at the end: a reader must be able to find them.
fn openings(games: &[Game], facts: &[GameFacts]) -> Vec<IndexEntry> {
    let mut codes: BTreeMap<&str, (References, &str)> = BTreeMap::new();
    let mut unclassified = Vec::new();
    for (number, known) in numbered(facts) {
        if known.eco.is_empty() {
            unclassified.push((number, Role::White));
            continue;
        }
        let entry = codes.entry(&known.eco).or_default();
        entry.0.push((number, Role::White));
        if entry.1.is_empty() {
            let own = games[number - 1].opening_name.as_deref().filter(|name| !name.is_empty());
            entry.1 = own.unwrap_or(&known.opening_name);
        }
    }

    let mut entries = Vec::new();
    let mut volume = None;
    for (code, (references, name)) in codes {
        let letter = code.chars().next();
        if letter != volume {
            volume = letter;
            let letter: String = letter.into_iter().collect();
            let label = match eco_letter_name(&letter) {
                "" => letter,
                name => format!("{letter} — {name}"),
            };
            entries.push(IndexEntry::heading(label, json!([code, ""])));
        }
        let label = if name.is_empty() { code.into() } else { format!("{code} {name}") };
        entries.push(IndexEntry::new(label, references, json!([code, "z"])));
    }
    if !unclassified.is_empty() {
        entries.push(IndexEntry::new("Unclassified", unclassified, json!(["\u{ffff}"])));
    }
    entries
}

/// Every game in book order.
fn games_in_order(games: &[Game]) -> Vec<IndexEntry> {
    numbered(games)
        .map(|(number, game)| {
            let (white, black) = (present(game.header("White")), present(game.header("Black")));
            let players = match (white, black) {
                ("", "") => "Game".to_string(),
                ("", name) | (name, "") => name.into(),
                _ => format!("{white} — {black}"),
            };
            let year = game.header("Date").split('.').next().unwrap_or("");
            let year = if year.chars().all(pystr::is_digit) { year } else { "" };
            let detail: Vec<&str> = [present(game.header("Event")), year, &game.result]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect();
            let label = format!("{players}   {}", detail.join(" "));
            let references = vec![(number, Role::White)];
            IndexEntry::new(pystr::strip(&label), references, json!([number]))
        })
        .collect()
}

/// One entry per material code, by family of ending. Games that never
/// simplified are collected at the end: an index that quietly drops half the
/// book is worse than one that says so.
fn endgames(facts: &[GameFacts]) -> Vec<IndexEntry> {
    let mut families: HashMap<&str, BTreeMap<&str, (References, bool)>> = HashMap::new();
    let mut unfinished = Vec::new();
    for (number, known) in numbered(facts) {
        let ending = &known.endgame;
        if !ending.reached {
            unfinished.push((number, Role::White));
            continue;
        }
        let codes = families.entry(&ending.family).or_default();
        let entry = codes.entry(&ending.code).or_default();
        entry.0.push((number, Role::White));
        entry.1 |= ending.opposite_bishops;
    }

    let mut entries = Vec::new();
    for (order, (family, name)) in FAMILY_NAMES.into_iter().enumerate() {
        let Some(codes) = families.remove(family) else { continue };
        let heading = IndexEntry::heading(name, json!([order, ""]));
        entries.push(heading.with([("family", family.into())]));
        let mut codes: Vec<_> = codes.into_iter().collect();
        codes.sort_by_cached_key(|(code, _)| (force_order(code), code.to_string()));
        for (code, (references, has_opposite_bishops)) in codes {
            let note = if has_opposite_bishops { " (opposite-coloured bishops)" } else { "" };
            let entry = IndexEntry::new(format!("{code}{note}"), references, json!([order, code]));
            entries.push(entry.with([("family", family.into()), ("material", code.into())]));
        }
    }
    if !unfinished.is_empty() {
        let sort_on = json!([FAMILY_NAMES.len(), ""]);
        let entry = IndexEntry::new("No endgame reached", unfinished, sort_on);
        entries.push(entry.with([("family", "none".into())]));
    }
    entries
}

/// Sorts material codes by the stronger side's forces, heaviest first, so that
/// a family runs Q, R, B, N, P rather than alphabetically.
fn force_order(code: &str) -> Vec<(usize, Reverse<i64>)> {
    let stronger = code.split(" vs ").next().unwrap_or("");
    stronger
        .split('+')
        .map(|part| {
            let letter = part.chars().find(|c| pystr::is_alpha(*c));
            let rank = letter.and_then(|letter| "QRBNPK".find(letter)).unwrap_or(9);
            let count: String = part.chars().filter(|c| pystr::is_digit(*c)).collect();
            (rank, Reverse(pystr::int(&count).unwrap_or(1)))
        })
        .collect()
}

const CATEGORIES: [(&str, &str); 4] = [
    ("tactical", "Tactical themes"),
    ("strategic", "Strategic themes"),
    ("endgame", "Endgame themes"),
    ("form", "Form and circumstance"),
];

fn category(tag: &ThemeTag) -> &'static str {
    THEMES.iter().find(|entry| entry.0 == tag.theme).map_or("tactical", |entry| entry.2)
}

/// One entry per theme, by category. `derive` of false keeps to the themes a
/// human marked.
fn themes(facts: &[GameFacts], derive: bool) -> Vec<IndexEntry> {
    /// The games with a theme, and where it was found.
    type Found = (BTreeSet<(usize, Role)>, BTreeSet<&'static str>);
    let mut found: IndexMap<&str, (&str, Found)> = IndexMap::new();
    for (number, known) in numbered(facts) {
        for tag in if derive { &known.themes } else { &known.manual_themes } {
            let entry =
                found.entry(&tag.theme).or_insert_with(|| (category(tag), Found::default()));
            entry.1.0.insert((number, Role::White));
            entry.1.1.insert(tag.origin.name());
        }
    }

    let mut entries = Vec::new();
    for (order, (category, name)) in CATEGORIES.into_iter().enumerate() {
        let mut themes: Vec<_> =
            found.iter().filter(|(_, (theirs, _))| *theirs == category).collect();
        if themes.is_empty() {
            continue;
        }
        let heading = IndexEntry::heading(name, json!([order, ""]));
        entries.push(heading.with([("category", category.into())]));
        themes.sort_by_cached_key(|(theme, _)| theme_name(theme).to_lowercase());
        for (theme, (_, (games, origins))) in themes {
            let name = theme_name(theme);
            let sort_on = json!([order, name.to_lowercase()]);
            let origins: Vec<&str> = origins.iter().copied().collect();
            let entry = IndexEntry::new(name, games.iter().copied().collect(), sort_on);
            entries.push(entry.with([("theme", theme.to_string()), ("origin", origins.join(","))]));
        }
    }
    entries
}

/// Every position the book puts a diagram on: the ones a reader can recognise
/// and come looking for.
///
/// They are told apart by a hash of the position rather than by FEN, so that one
/// reached by two move orders in two games is one entry, which is the
/// cross-reference a reader cannot make by hand.
fn positions(games: &[Game]) -> Vec<IndexEntry> {
    type Places = BTreeSet<(usize, Role)>;
    let mut collected: IndexMap<u64, (&str, Places)> = IndexMap::new();
    for (number, game) in numbered(games) {
        let shown = game.walk().into_iter().map(|(mv, _)| mv).filter(|mv| mv.diagram.is_some());
        let start = game.start_fen.as_deref().filter(|_| game.start_diagram);
        for fen in shown.map(|mv| mv.fen_after.as_str()).chain(start) {
            // A malformed FEN is reported by the parser, not here.
            if !fen.is_empty()
                && let Ok(board) = Board::from_fen(fen)
            {
                let entry = collected.entry(zobrist_hash(&board));
                entry.or_insert_with(|| (fen, BTreeSet::new())).1.insert((number, Role::White));
            }
        }
    }
    let mut entries: Vec<(&str, &str, IndexEntry)> = collected
        .into_iter()
        .map(|(key, (fen, references))| {
            let mut fields = fen.split(' ');
            let placement = fields.next().unwrap_or("");
            let turn = fields.next().unwrap_or("w");
            let references = references.into_iter().collect();
            let entry = IndexEntry::new(placement, references, json!([placement, turn])).with([
                ("fen", fen.to_string()),
                ("zobrist", format!("{key:016x}")),
                ("stm", turn.to_string()),
            ]);
            (placement, turn, entry)
        })
        .collect();
    entries.sort_by_key(|(placement, turn, _)| (*placement, *turn));
    entries.into_iter().map(|(.., entry)| entry).collect()
}
