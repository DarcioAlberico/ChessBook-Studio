//! Book templates: a stylesheet and a few layout decisions.
//!
//! A template never changes the markup, whose classes are frozen in
//! chessbook/MARKUP.md, so a book can be restyled after it is written. The CSS
//! uses properties that have worked for a decade, because EPUB readers disagree
//! about anything newer.

use indexmap::IndexMap;

use crate::core::game::Game;
use crate::error::{Error, Result};
use crate::json::{Get, Map, Value, json, text_of};
use crate::pystr;

/// What every template builds on.
pub const BASE_CSS: &str = include_str!("styles/base.css");

/// One book design.
#[derive(Clone, Copy, Debug)]
pub struct Template {
    pub identifier: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub stylesheet: &'static str,
    pub diagram_size_mm: f64,
    pub max_variation_depth: i64,
    pub run_in_prose: bool,
    /// For the designs where a set-up position is the point.
    pub diagram_start_position: bool,
}

const PLAIN: Template = Template {
    identifier: "",
    display_name: "",
    description: "",
    stylesheet: "",
    diagram_size_mm: 45.0,
    max_variation_depth: 0,
    run_in_prose: false,
    diagram_start_position: false,
};

pub static TEMPLATES: [Template; 9] = [
    Template {
        identifier: "nic-classic",
        display_name: "Annotated Games",
        description: "Bold main line, roman prose, nested variations. The default.",
        stylesheet: include_str!("styles/nic-classic.css"),
        ..PLAIN
    },
    Template {
        identifier: "flowing",
        display_name: "Flowing Analysis",
        description: "The tiered typography set as continuous prose: the move, its note and its \
                      variation share a paragraph, as in the PGN. A move's second variation \
                      starts a new one.",
        stylesheet: include_str!("styles/flowing.css"),
        run_in_prose: true,
        ..PLAIN
    },
    Template {
        identifier: "tiered",
        display_name: "Tiered Variations",
        description: "Bold main line, roman prose, italic variations, tinted sub-variations. The \
                      depth of a line reads off the type.",
        stylesheet: include_str!("styles/tiered.css"),
        ..PLAIN
    },
    Template {
        identifier: "informator",
        display_name: "Informator",
        description: "Notation-first and dense, for survey and reference volumes.",
        stylesheet: include_str!("styles/informator.css"),
        diagram_size_mm: 38.0,
        max_variation_depth: 4,
        ..PLAIN
    },
    Template {
        identifier: "everyman",
        display_name: "Instructional",
        description: "Prose-led with large diagrams, for teaching books.",
        stylesheet: include_str!("styles/everyman.css"),
        diagram_size_mm: 60.0,
        ..PLAIN
    },
    Template {
        identifier: "puzzle-book",
        display_name: "Exercises",
        description: "Diagram-first, headers suppressed, for exercise collections.",
        stylesheet: include_str!("styles/puzzle-book.css"),
        diagram_size_mm: 70.0,
        diagram_start_position: true,
        ..PLAIN
    },
    Template {
        identifier: "nic-yearbook",
        display_name: "Opening Survey",
        description: "Theory-first: the ECO code leads and the players are a credit line.",
        stylesheet: include_str!("styles/nic-yearbook.css"),
        diagram_size_mm: 34.0,
        max_variation_depth: 5,
        ..PLAIN
    },
    Template {
        identifier: "quality-chess",
        display_name: "Modern Hardback",
        description: "Generous instructional layout with large diagrams and sans-serif furniture.",
        stylesheet: include_str!("styles/quality-chess.css"),
        diagram_size_mm: 65.0,
        max_variation_depth: 3,
        ..PLAIN
    },
    Template {
        identifier: "tournament-bulletin",
        display_name: "Bulletin",
        description: "Compact and unornamented, for same-day tournament bulletins.",
        stylesheet: include_str!("styles/tournament-bulletin.css"),
        diagram_size_mm: 32.0,
        max_variation_depth: 2,
        ..PLAIN
    },
];

impl Template {
    pub fn css(&self) -> String {
        [BASE_CSS, self.stylesheet].concat()
    }

    pub fn to_value(&self) -> Value {
        json!({
            "id": self.identifier,
            "display_name": self.display_name,
            "description": self.description,
            "diagram_size_mm": self.diagram_size_mm,
            "figurine": true,
            "max_variation_depth": self.max_variation_depth,
            "diagram_start_position": self.diagram_start_position,
            "run_in_prose": self.run_in_prose,
        })
    }
}

pub fn load_template(identifier: &str) -> Result<&'static Template> {
    TEMPLATES.iter().find(|template| template.identifier == identifier).ok_or_else(|| {
        let known: Vec<&str> = TEMPLATES.iter().map(|template| template.identifier).collect();
        let name = pystr::repr(identifier);
        Error::value(format!("unknown template {name}; available: {}", known.join(", ")))
    })
}

/// How games are grouped into chapters.
#[derive(Clone, Debug, PartialEq)]
pub struct ChapterRule {
    /// `none` keeps one flat sequence, `header` groups by a PGN tag, `count`
    /// cuts every so many games.
    pub mode: String,
    pub header: String,
    pub size: i64,
    pub titles: Map<String, Value>,
}

impl Default for ChapterRule {
    fn default() -> Self {
        ChapterRule { mode: "none".into(), header: "Event".into(), size: 20, titles: Map::new() }
    }
}

impl ChapterRule {
    pub fn from_value(data: &Value) -> ChapterRule {
        ChapterRule {
            mode: data.text_or("mode", "none"),
            header: data.text_or("header", "Event"),
            size: data.integer("size", 20),
            titles: data.entries("titles"),
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "mode": self.mode,
            "header": self.header,
            "size": self.size,
            "titles": self.titles,
        })
    }

    /// Chapter titles, each with the positions of its games, in book order.
    pub fn group(&self, games: &[Game]) -> Result<Vec<(String, Vec<usize>)>> {
        let all: Vec<usize> = (0..games.len()).collect();
        if games.is_empty() || self.mode == "none" {
            return Ok(vec![(String::new(), all)]);
        }
        match self.mode.as_str() {
            "count" => {
                let step = usize::try_from(self.size).unwrap_or(1).max(1);
                Ok(all
                    .chunks(step)
                    .map(|chunk| {
                        let title = format!("Games {}–{}", chunk[0] + 1, chunk[0] + chunk.len());
                        (title, chunk.to_vec())
                    })
                    .collect())
            }
            // In order of first appearance: a tournament book follows the
            // tournament, not the alphabet.
            "header" => {
                let mut chapters: IndexMap<&str, Vec<usize>> = IndexMap::new();
                for (index, game) in games.iter().enumerate() {
                    let value = game.headers.get(&self.header).map_or("", |v| pystr::strip(v));
                    let value = if value.is_empty() { "Other" } else { value };
                    chapters.entry(value).or_default().push(index);
                }
                let title = |value: &str| self.titles.get(value).map_or(value.into(), text_of);
                Ok(chapters.into_iter().map(|(value, games)| (title(value), games)).collect())
            }
            mode => Err(Error::value(format!("unknown chapter rule {}", pystr::repr(mode)))),
        }
    }
}
