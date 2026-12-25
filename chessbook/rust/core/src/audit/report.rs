//! What is actually in this book?
//!
//! The inventories of chessbook/SPEC.md, section 8.2: the games, the diagrams
//! and what they cost, the symbols and the language of the notation, and the
//! fonts. Between them they answer what a file listing cannot.

use std::collections::BTreeSet;

use indexmap::IndexMap;

use super::markup::{
    DIAGRAM, Document, FontUsage, GAME, IMAGE, LINE, Languages, attributes, field, group, moves_in,
    patterns, resolve_path, section_text, text_of,
};
use crate::json::{Value, json};
use crate::pystr;

/// The contents of a header field, by its class.
macro_rules! header_field {
    ($class:literal) => {
        concat!(
            r#"(?s)<(?:span|p|time)\b[^>]*\bclass="[^"]*\b"#,
            $class,
            r#"\b[^"]*"[^>]*>(.*?)</(?:span|p|time)\s*>"#
        )
    };
}

/// A player's line, which has the rating as well as the name.
macro_rules! player_line {
    ($class:literal) => {
        concat!(r#"(?s)<p\b[^>]*\bclass="[^"]*\b"#, $class, r#"\b[^"]*"[^>]*>(.*?)</p\s*>"#)
    };
}

patterns! {
    NAG = r#"(?s)<span\b(?P<attrs>[^>]*\bclass="[^"]*\bcb-nag\b[^"]*"[^>]*)>(?P<text>.*?)</span\s*>"#;
    WHITE_LINE = player_line!("cb-white");
    BLACK_LINE = player_line!("cb-black");
    WHITE = header_field!("cb-white");
    BLACK = header_field!("cb-black");
    NAME = header_field!("cb-name");
    RESULT = header_field!("cb-result");
    EVENT = header_field!("cb-event-name");
    ECO = header_field!("cb-eco");
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameRow {
    pub number: usize,
    pub bookpath: String,
    pub white: String,
    pub black: String,
    pub result: String,
    pub event: String,
    pub eco: String,
    pub moves: usize,
    pub diagrams: usize,
}

/// One position, and the file it is drawn in.
#[derive(Clone, Debug, PartialEq)]
pub struct DiagramRow {
    pub fen: String,
    pub href: String,
    pub mode: String,
    pub uses: usize,
    pub bytes: i64,
    pub used_in: Vec<String>,
}

/// A symbol, as the book prints it, and the code the markup gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct SymbolRow {
    pub symbol: String,
    pub nag: Option<i64>,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FontRow {
    pub family: String,
    pub is_embedded: bool,
    pub href: String,
    pub bytes: i64,
    pub is_used: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BookReport {
    pub games: Vec<GameRow>,
    /// The largest first: the file that explains a book's size is on top.
    pub diagrams: Vec<DiagramRow>,
    /// The most used first.
    pub notation: Vec<SymbolRow>,
    pub fonts: Vec<FontRow>,
    /// The languages that could have written every move of the book.
    pub notation_languages: Vec<&'static str>,
}

impl BookReport {
    pub fn to_value(&self) -> Value {
        let games = self.games.iter().map(|row| {
            json!({
                "number": row.number,
                "bookpath": row.bookpath,
                "white": row.white,
                "black": row.black,
                "result": row.result,
                "event": row.event,
                "eco": row.eco,
                "moves": row.moves,
                "diagrams": row.diagrams,
            })
        });
        let diagrams = self.diagrams.iter().map(|row| {
            json!({
                "fen": row.fen,
                "href": row.href,
                "mode": row.mode,
                "uses": row.uses,
                "bytes": row.bytes,
                "used_in": row.used_in,
            })
        });
        let notation = self
            .notation
            .iter()
            .map(|row| json!({"symbol": row.symbol, "nag": row.nag, "count": row.count}));
        let fonts = self.fonts.iter().map(|row| {
            json!({
                "family": row.family,
                "embedded": row.is_embedded,
                "href": row.href,
                "bytes": row.bytes,
                "used": row.is_used,
            })
        });
        json!({
            "games": games.collect::<Vec<_>>(),
            "diagrams": diagrams.collect::<Vec<_>>(),
            "notation": notation.collect::<Vec<_>>(),
            "fonts": fonts.collect::<Vec<_>>(),
            "notation_languages": self.notation_languages,
            "total_diagram_bytes": self.diagrams.iter().map(|row| row.bytes).sum::<i64>(),
        })
    }
}

/// The size of every file in the book, by its path.
#[derive(Clone, Debug, Default)]
pub struct Sizes(pub IndexMap<String, i64>);

impl Sizes {
    fn of(&self, bookpath: &str) -> i64 {
        if let Some(size) = self.0.get(bookpath) {
            return *size;
        }
        let tail = bookpath.trim_start_matches('/');
        let is_it = |known: &str| {
            known.strip_suffix(tail).is_some_and(|rest| rest.is_empty() || rest.ends_with('/'))
        };
        self.0.iter().find(|(known, _)| is_it(known)).map_or(0, |(_, size)| *size)
    }
}

pub fn build_report(documents: &[Document], stylesheets: &[Document], sizes: &Sizes) -> BookReport {
    let mut report = BookReport::default();
    let mut positions: IndexMap<String, DiagramRow> = IndexMap::new();
    let mut symbols: IndexMap<(String, String), usize> = IndexMap::new();
    let mut languages: Option<Languages> = None;
    for Document { bookpath, text } in documents {
        for game in GAME.captures_iter(text) {
            let Some(tag) = game.get(0) else { continue };
            let number = report.games.len() + 1;
            let section = section_text(text, tag.end());
            report.games.push(game_row(number, bookpath, group(&game, "attrs"), section));
        }
        for figure in DIAGRAM.captures_iter(text) {
            let (tag, body) = (group(&figure, "attrs"), group(&figure, "body"));
            record_diagram(&mut positions, bookpath, tag, body, sizes);
        }
        for symbol in NAG.captures_iter(text) {
            let tag = attributes(group(&symbol, "attrs"));
            let code = tag.get("data-nag").copied().unwrap_or("");
            *symbols.entry((text_of(group(&symbol, "text")), code.into())).or_default() += 1;
        }
        for possible in moves_in(text).iter().filter_map(|mv| Languages::of(&mv.san)) {
            languages = Some(languages.map_or(possible, |known| known.and(possible)));
        }
    }

    report.diagrams = positions.into_values().collect();
    report.diagrams.sort_by(|a, b| (b.bytes, &a.fen).cmp(&(a.bytes, &b.fen)));
    report.notation = symbols
        .into_iter()
        .map(|((symbol, code), count)| {
            let is_code = !code.is_empty() && code.chars().all(pystr::is_digit);
            SymbolRow { symbol, nag: pystr::int(&code).filter(|_| is_code), count }
        })
        .collect();
    report.notation.sort_by_key(|row| std::cmp::Reverse(row.count));
    report.fonts = font_rows(stylesheets, sizes);
    report.notation_languages = languages.map(Languages::names).unwrap_or_default();
    report
}

fn game_row(number: usize, bookpath: &str, tag: &str, section: &str) -> GameRow {
    let tag = attributes(tag);
    let or_printed = |name, pattern| match tag.get(name).copied().unwrap_or("") {
        "" => field(pattern, section),
        value => value.into(),
    };
    let player = |line: &regex::Regex, bare: &regex::Regex| match line.captures(section) {
        Some(line) => match field(&NAME, &line[1]) {
            name if name.is_empty() => text_of(&line[1]),
            name => name,
        },
        None => field(bare, section),
    };
    GameRow {
        number,
        bookpath: bookpath.into(),
        white: player(&WHITE_LINE, &WHITE),
        black: player(&BLACK_LINE, &BLACK),
        result: or_printed("data-result", &RESULT),
        event: field(&EVENT, section),
        eco: or_printed("data-eco", &ECO),
        // Moves, as books count them: a game of 84 plies has 42.
        moves: main_line_plies(section).div_ceil(2),
        diagrams: DIAGRAM.find_iter(section).count(),
    }
}

/// The moves of the game itself, without those of its variations.
fn main_line_plies(section: &str) -> usize {
    let mut lines = LINE.captures_iter(section).peekable();
    if lines.peek().is_none() {
        return moves_in(section).len();
    }
    lines
        .filter(|line| group(line, "attrs").contains("cb-mainline"))
        .map(|line| moves_in(group(&line, "body")).len())
        .sum()
}

fn record_diagram(
    positions: &mut IndexMap<String, DiagramRow>,
    bookpath: &str,
    tag: &str,
    body: &str,
    sizes: &Sizes,
) {
    let tag = attributes(tag);
    let fen = tag.get("data-fen").copied().unwrap_or("");
    if fen.is_empty() {
        return;
    }
    let row = positions.entry(fen.into()).or_insert_with(|| DiagramRow {
        fen: fen.into(),
        href: String::new(),
        mode: tag.get("data-mode").copied().unwrap_or("svg").into(),
        uses: 0,
        bytes: 0,
        used_in: Vec::new(),
    });
    row.uses += 1;
    if !row.used_in.iter().any(|known| known == bookpath) {
        row.used_in.push(bookpath.into());
    }
    for image in IMAGE.captures_iter(body) {
        if let Some(source) = attributes(&image[1]).get("src").filter(|source| !source.is_empty()) {
            row.href = resolve_path(bookpath, source);
            // Counted once: a diagram in three chapters is one file.
            row.bytes = sizes.of(&row.href);
        }
    }
}

fn font_rows(stylesheets: &[Document], sizes: &Sizes) -> Vec<FontRow> {
    let mut embedded: IndexMap<String, String> = IndexMap::new();
    let mut used = BTreeSet::new();
    for sheet in stylesheets {
        // Sheet by sheet, because an address is relative to the sheet it is in.
        let mut fonts = FontUsage::default();
        fonts.read(&sheet.text);
        used.extend(fonts.used);
        for (family, href) in fonts.embedded {
            let href = match href.as_str() {
                "" => String::new(),
                href => resolve_path(&sheet.bookpath, href),
            };
            embedded.insert(family, href);
        }
    }
    let families: BTreeSet<&String> = used.iter().chain(embedded.keys()).collect();
    families
        .into_iter()
        .map(|family| {
            let href = embedded.get(family).cloned().unwrap_or_default();
            FontRow {
                is_embedded: embedded.contains_key(family),
                bytes: if href.is_empty() { 0 } else { sizes.of(&href) },
                href,
                is_used: used.contains(family),
                family: family.clone(),
            }
        })
        .collect()
}
