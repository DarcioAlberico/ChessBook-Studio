//! Does this book still say what its author meant?
//!
//! * **Error**: the book states something false. An illegal move, a position
//!   that does not parse, a diagram that is not of the move above it.
//! * **Warning**: the book contradicts itself, and a person has to say which
//!   side is right. A source often knows its own game better than a derivation.
//! * **Info**: worth knowing and not worth fixing on its own.
//!
//! The checks come from chessbook/SPEC.md, section 8.1.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

use indexmap::IndexMap;

use super::markup::{
    DIAGRAM, Document, FontUsage, GAME, IMAGE, LINE, Languages, PrintedMove, TAG, attributes,
    field, group, is_external, moves_in, patterns, resolve_path, section_text, span_body, text_of,
};
use crate::board::Board;
use crate::core::san::{PIECE_LETTERS, PIECES, Target, letters_for, translate_san};
use crate::json::{Value, json};
use crate::layout::basic::FIGURINE_SUFFIX;
use crate::pystr;

patterns! {
    // Run-in prose has brackets of its own, which open no variation.
    ASIDE = r#"<span\b[^>]*\bclass="[^"]*\bcb-(?:comment|nag)\b[^"]*"[^>]*>"#;
    NAME = r#"(?s)<span\b[^>]*\bclass="[^"]*\bcb-name\b[^"]*"[^>]*>(.*?)</span\s*>"#;
    INITIAL = r"\b[A-Z]\.";
    RESULT = r#"(?s)<p\b[^>]*\bclass="[^"]*\bcb-result\b[^"]*"[^>]*>(.*?)</p\s*>"#;
    ECO = r#"(?s)<span\b[^>]*\bclass="[^"]*\bcb-eco\b[^"]*"[^>]*>(.*?)</span\s*>"#;
}

/// Chess fonts whose redistribution has to be settled font by font; see
/// chessbook/FONTS.md. Being here does not mean that one is unlicensed.
const LICENCE_REQUIRED: [&str; 13] = [
    "chess merida",
    "merida",
    "chess alpha",
    "alpha",
    "chess cases",
    "chess leipzig",
    "leipzig",
    "chess utrecht",
    "utrecht",
    "fritz",
    "informator",
    "chess motif",
    "motif",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub fn name(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

/// One thing worth telling the author about. Line 0 is the whole book.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub severity: Severity,
    pub bookpath: String,
    pub line: usize,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ValidationReport {
    /// Errors first, and then by where they are.
    pub issues: Vec<Issue>,
}

impl ValidationReport {
    fn add(&mut self, severity: Severity, at: (&str, usize), message: impl Into<String>) {
        let (bookpath, line) = at;
        self.issues.push(Issue {
            severity,
            bookpath: bookpath.into(),
            line,
            message: message.into(),
        });
    }

    fn count(&self, severity: Severity) -> usize {
        self.issues.iter().filter(|issue| issue.severity == severity).count()
    }

    pub fn to_value(&self) -> Value {
        let issues: Vec<Value> = self
            .issues
            .iter()
            .map(|issue| {
                json!({
                    "severity": issue.severity.name(),
                    "bookpath": issue.bookpath,
                    "line": issue.line,
                    "message": issue.message,
                })
            })
            .collect();
        json!({
            "issues": issues,
            "error_count": self.count(Severity::Error),
            "warning_count": self.count(Severity::Warning),
            "info_count": self.count(Severity::Info),
        })
    }
}

/// What a book is checked with besides its documents.
#[derive(Default)]
pub struct Surroundings<'a> {
    /// The path of every file the book has.
    pub files: Vec<String>,
    pub stylesheets: &'a [Document],
    /// Fonts the author has recorded a licence for.
    pub declared_licences: Vec<String>,
}

pub fn validate_book(documents: &[Document], around: &Surroundings) -> ValidationReport {
    let files = around.files.iter().map(|file| file.trim_start_matches('/')).collect();
    let mut check = Check { files, ..Check::default() };
    for document in documents {
        check.document(document);
    }
    check.duplicate_games();
    check.duplicate_diagrams();
    check.mixed_notation();
    let mut fonts = FontUsage::default();
    for sheet in around.stylesheets {
        fonts.read(&sheet.text);
    }
    check.fonts(&fonts, &around.declared_licences);

    let mut report = check.report;
    report
        .issues
        .sort_by(|a, b| (a.severity, &a.bookpath, a.line).cmp(&(b.severity, &b.bookpath, b.line)));
    report
}

#[derive(Default)]
struct Check<'a> {
    files: HashSet<&'a str>,
    report: ValidationReport,
    /// Where each game is, by its moves.
    games: IndexMap<String, Vec<(&'a str, usize)>>,
    /// The pictures drawn of each position.
    pictures: IndexMap<&'a str, BTreeSet<String>>,
    /// The documents with moves that these languages could have written.
    notations: IndexMap<Languages, Vec<&'a str>>,
}

/// A document, with what is needed to say where something is in it.
struct Place<'a> {
    bookpath: &'a str,
    newlines: Vec<usize>,
    /// Each game's opening tag, as where it starts and ends.
    games: Vec<(usize, usize)>,
    /// The position after each move, by where the move is.
    positions: Vec<(usize, Board)>,
}

impl<'a> Place<'a> {
    fn new(document: &'a Document) -> Place<'a> {
        Place {
            bookpath: &document.bookpath,
            newlines: document.text.match_indices('\n').map(|(at, _)| at).collect(),
            games: GAME.find_iter(&document.text).map(|game| (game.start(), game.end())).collect(),
            positions: Vec::new(),
        }
    }

    fn at(&self, offset: usize) -> (&'a str, usize) {
        (self.bookpath, self.newlines.partition_point(|newline| *newline < offset) + 1)
    }

    /// The position after the last move before `offset`, in the same game.
    fn position_before(&self, offset: usize) -> Option<&Board> {
        let game = self.games.partition_point(|(_, end)| *end <= offset);
        let floor = game.checked_sub(1).map_or(0, |game| self.games[game].0);
        let last = self.positions.partition_point(|(at, _)| *at < offset).checked_sub(1)?;
        let (at, board) = &self.positions[last];
        (*at > floor).then_some(board)
    }
}

/// A move whose `data-uci` leads where `data-fen` says.
struct Confirmed<'t> {
    at: (&'t str, usize),
    printed: PrintedMove<'t>,
    before: Board,
    after: Board,
    /// The languages in which it reads as the move it is, by their place in
    /// [`PIECE_LETTERS`].
    languages: u32,
}

impl<'a> Check<'a> {
    fn document(&mut self, document: &'a Document) {
        let text = &document.text;
        let mut place = Place::new(document);
        let mut confirmed = Vec::new();
        for line in LINE.captures_iter(text) {
            if let Some(body) = line.name("body") {
                self.line(body.as_str(), body.start(), &mut place, &mut confirmed);
            }
        }
        self.spelling(confirmed);
        for found in DIAGRAM.captures_iter(text) {
            let start = found.get(0).map_or(0, |figure| figure.start());
            self.diagram(group(&found, "attrs"), group(&found, "body"), start, &place);
        }
        for found in GAME.captures_iter(text) {
            let Some(tag) = found.get(0) else { continue };
            let section = section_text(text, tag.end());
            let at = place.at(tag.start());
            let moves: Vec<String> = moves_in(section).into_iter().map(|mv| mv.san).collect();
            let moves = moves.join(" ");
            if !moves.is_empty() {
                self.games.entry(moves).or_default().push(at);
            }
            self.game_header(at, group(&found, "attrs"), section);
        }
    }

    /// Follows one line of moves, and the variations bracketed in it.
    fn line(
        &mut self,
        body: &'a str,
        base: usize,
        place: &mut Place<'a>,
        confirmed: &mut Vec<Confirmed<'a>>,
    ) {
        let mut previous: Option<Board> = None;
        // The position each open bracket interrupted.
        let mut interrupted = Vec::new();
        let mut done = 0;
        for printed in moves_in(body) {
            for bracket in brackets(body.get(done..printed.start).unwrap_or("")) {
                if "([{".contains(bracket) {
                    interrupted.push(previous.take());
                } else {
                    previous = interrupted.pop().flatten();
                }
            }
            done = printed.end;

            // Without a position it was written before the markup contract.
            let fen = printed.attributes.get("data-fen").copied().unwrap_or("");
            if fen.is_empty() {
                continue;
            }
            let at = place.at(base + printed.start);
            let board = match Board::from_fen(fen) {
                Ok(board) => board,
                Err(error) => {
                    let san = if printed.san.is_empty() { "?" } else { &printed.san };
                    let message =
                        format!("Move {san}: the position in data-fen will not parse — {error}");
                    self.report.add(Severity::Error, at, message);
                    previous = None;
                    continue;
                }
            };
            place.positions.push((base + printed.start, board));
            if let Some(languages) = Languages::of(&printed.san) {
                self.notations.entry(languages).or_default().push(place.bookpath);
            }
            // The first move of a line goes on from a position the text does
            // not state, and guessing it would report good analysis as illegal.
            if let Some(before) = previous.replace(board) {
                let uci = printed.attributes.get("data-uci").copied().unwrap_or("");
                let mut played = before;
                if played.push_uci(uci).is_ok() && played.fen() == board.fen() {
                    confirmed.push(Confirmed { at, printed, before, after: board, languages: 0 });
                } else {
                    self.follows(at, &printed, &before, &board);
                }
            }
        }
    }

    /// Does each move read as the move its `data-uci` says it is?
    ///
    /// The text alone cannot tell: `R` is a rook in English and a king in
    /// Portuguese. It has to name the move in the notation of the document,
    /// which is the language that explains most of its moves, or in English.
    fn spelling(&mut self, mut confirmed: Vec<Confirmed>) {
        let mut votes = [0; PIECE_LETTERS.len()];
        for mv in &mut confirmed {
            let uci = mv.printed.attributes.get("data-uci").copied().unwrap_or("");
            let english = mv.before.parse_uci(uci).and_then(|played| mv.before.san(played));
            let english = english.unwrap_or_default();
            let shown = visible_san(&mv.printed);
            let shown = bare(&shown);
            for (index, (language, _)) in PIECE_LETTERS.iter().enumerate() {
                if bare(&translate_san(&english, "en", Target::language(language))) == shown {
                    mv.languages |= 1 << index;
                    votes[index] += 1;
                }
            }
        }
        let most = votes.iter().max().copied().unwrap_or(0);
        let mut spoken = 0;
        for (index, (language, _)) in PIECE_LETTERS.iter().enumerate() {
            if *language == "en" || votes[index] == most && most > 0 {
                spoken |= 1 << index;
            }
        }
        for mv in confirmed.iter().filter(|mv| mv.languages & spoken == 0) {
            // A second language is the consistency check's business. Here the
            // move only has to be readable without guessing.
            self.follows(mv.at, &mv.printed, &mv.before, &mv.after);
        }
    }

    /// Can the move be played in the position before it, and does it lead to
    /// the one it states?
    fn follows(&mut self, at: (&str, usize), printed: &PrintedMove, before: &Board, after: &Board) {
        let san = &printed.san;
        if san.is_empty() {
            return;
        }
        let mut board = *before;
        let message = if board.push_san(&plain_san(printed)).is_err() {
            format!("Move {san} cannot be played in the position before it")
        } else if board.fen() != after.fen() {
            format!("Move {san}: data-fen is not the position this move produces")
        } else {
            return;
        };
        self.report.add(Severity::Error, at, message);
    }

    fn diagram(&mut self, tag: &'a str, body: &'a str, start: usize, place: &Place<'a>) {
        let at = place.at(start);
        let fen = attributes(tag).get("data-fen").copied().unwrap_or("");
        let problem = if fen.is_empty() {
            Some("Diagram has no data-fen".to_string())
        } else {
            match Board::from_fen(fen) {
                Err(error) => {
                    Some(format!("Diagram: the position in data-fen will not parse — {error}"))
                }
                // The clocks may differ: they are not to be seen in a diagram.
                Ok(board) => place
                    .position_before(start)
                    .filter(|expected| expected.board_fen() != board.board_fen())
                    .map(|_| "Diagram does not show the position of the move above it".into()),
            }
        };
        if let Some(problem) = problem {
            self.report.add(Severity::Error, at, problem);
        }

        for image in IMAGE.captures_iter(body) {
            let image = attributes(image.extract::<1>().1[0]);
            let source = image.get("src").copied().unwrap_or("");
            if !source.is_empty() {
                let path = resolve_path(place.bookpath, source);
                if !is_external(source) && !self.has_file(&path) {
                    let message = format!("Diagram image not found in the book: {source}");
                    self.report.add(Severity::Error, at, message);
                }
                if !fen.is_empty() {
                    self.pictures.entry(fen).or_default().insert(path);
                }
            }
            if pystr::strip(image.get("alt").copied().unwrap_or("")).is_empty() {
                self.report.add(Severity::Warning, at, "Diagram image has no alt text");
            }
        }
    }

    fn has_file(&self, path: &str) -> bool {
        let path = path.trim_start_matches('/');
        let is_below =
            |file: &&str| file.strip_suffix(path).is_some_and(|rest| rest.ends_with('/'));
        self.files.contains(path) || self.files.iter().any(is_below)
    }

    fn game_header(&mut self, at: (&str, usize), tag: &str, section: &str) {
        let tag = attributes(tag);
        let attribute = |name| pystr::strip(tag.get(name).copied().unwrap_or(""));

        let stated = attribute("data-result");
        let printed = result_token(&field(&RESULT, section)).unwrap_or("");
        let is_same = result_token(stated).unwrap_or(stated) == printed;
        if !stated.is_empty() && !printed.is_empty() && !is_same {
            let message = format!("The game is marked {stated} but the moves end {printed}");
            self.report.add(Severity::Warning, at, message);
        }

        let declared = attribute("data-eco").to_uppercase();
        let printed = field(&ECO, section).to_uppercase();
        if !declared.is_empty() && !printed.is_empty() && declared != printed {
            let message =
                format!("The game is coded {declared} but the opening line says {printed}");
            self.report.add(Severity::Warning, at, message);
        }

        // `Carlsen, M.` and `Carlsen, Magnus` read as two players. The index
        // takes them for one, and the author may not want that.
        for name in NAME.captures_iter(section) {
            let name = text_of(&name[1]);
            if name.contains(',') && INITIAL.is_match(&name) {
                let message = format!(
                    "Player name \"{name}\" is abbreviated; it may not match the same player \
                     written out in full"
                );
                self.report.add(Severity::Warning, at, message);
            }
        }
    }

    fn duplicate_games(&mut self) {
        for places in self.games.values() {
            if let [first, others @ ..] = places.as_slice()
                && !others.is_empty()
            {
                let others: Vec<String> =
                    others.iter().map(|(path, line)| format!("{path} line {line}")).collect();
                let message = format!("This game also appears at {}", others.join(", "));
                self.report.add(Severity::Info, *first, message);
            }
        }
    }

    fn duplicate_diagrams(&mut self) {
        for paths in self.pictures.values().filter(|paths| paths.len() > 1) {
            let count = paths.len();
            let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
            let all = paths.join(", ");
            let message = format!("The same position is stored in {count} separate files: {all}");
            self.report.add(Severity::Info, (paths[0], 0), message);
        }
    }

    /// A book with `Nf3` and `Cf3` was put together from two sources.
    ///
    /// The question is whether one language explains every move. Asking each
    /// move for its language would not do: `C` is a knight in three of them.
    fn mixed_notation(&mut self) {
        let all = self.notations.keys().copied();
        let (Some(common), Some(seen)) =
            (all.clone().reduce(Languages::and), all.reduce(Languages::or))
        else {
            return;
        };
        if common.is_empty() {
            let first = self.notations.values().next().and_then(|paths| paths.iter().min());
            let languages = seen.names().join(", ");
            let message = format!(
                "The book mixes piece letters from more than one language; the moves are \
                 consistent with none of {languages}"
            );
            self.report.add(Severity::Warning, (first.copied().unwrap_or(""), 0), message);
        }
    }

    fn fonts(&mut self, fonts: &FontUsage, declared_licences: &[String]) {
        let is_listed = |family: &str| LICENCE_REQUIRED.contains(&family);
        let whole_book = ("", 0);
        let mut embedded: Vec<(&String, &String)> = fonts.embedded.iter().collect();
        embedded.sort_unstable();
        let here: HashSet<String> = embedded.iter().map(|(name, _)| name.to_lowercase()).collect();
        for family in &fonts.used {
            let key = family.to_lowercase();
            if is_listed(&key) && !here.contains(&key) {
                let message = format!(
                    "Chess font \"{family}\" is used but not embedded; readers without it \
                     installed will show nothing"
                );
                self.report.add(Severity::Error, whole_book, message);
            }
        }
        let licensed: HashSet<String> =
            declared_licences.iter().map(|name| pystr::strip(name).to_lowercase()).collect();
        for (family, href) in embedded {
            let file = href.trim_start_matches(['.', '/']);
            if !href.is_empty() && !self.files.iter().any(|known| known.ends_with(file)) {
                let message = format!(
                    "Embedded font \"{family}\" points at {href}, which the book does not carry"
                );
                self.report.add(Severity::Error, whole_book, message);
            }
            let typeface = licence_key(family);
            if is_listed(&typeface) && !licensed.contains(&typeface) {
                let message = format!(
                    "Font \"{family}\" is embedded with no recorded licence to redistribute it"
                );
                self.report.add(Severity::Warning, whole_book, message);
            }
        }
    }
}

/// The typeface whose redistribution is in question. Figurines are a second
/// subset of the same font, under a name of their own. Only that one ending is
/// taken off: a book set in Alpha Sans owes nobody a chess font licence.
fn licence_key(family: &str) -> String {
    let key = pystr::strip(family).to_lowercase();
    let key = key.strip_suffix(&FIGURINE_SUFFIX.to_lowercase()).unwrap_or(&key);
    pystr::strip(key).into()
}

/// The brackets printed between two moves that delimit variations.
fn brackets(markup: &str) -> Vec<char> {
    let mut markup = markup.to_string();
    while let Some(aside) = ASIDE.find(&markup) {
        let (start, open) = (aside.start(), aside.end());
        let (_, end) = span_body(&markup, open);
        markup.replace_range(start..end, "");
    }
    TAG.replace_all(&markup, "").chars().filter(|c| "()[]{}".contains(*c)).collect()
}

/// A result, however it is written, as the data attribute writes it. ½-½ is set
/// with a hyphen or with a dash, and that is typography, not a disagreement.
fn result_token(text: &str) -> Option<&'static str> {
    Some(match text {
        "1-0" => "1-0",
        "0-1" => "0-1",
        "1/2-1/2" | "1/2" | "½-½" | "½–½" | "½—½" => "1/2-1/2",
        "*" => "*",
        _ => return None,
    })
}

/// Figurines as English letters. SAN does not say whose piece it is.
fn unfigured(san: &str) -> String {
    let mut out = String::with_capacity(san.len());
    for c in san.chars() {
        match c {
            '♔' | '♚' => out.push('K'),
            '♕' | '♛' => out.push('Q'),
            '♖' | '♜' => out.push('R'),
            '♗' | '♝' => out.push('B'),
            '♘' | '♞' => out.push('N'),
            '♙' | '♟' => {}
            other => out.push(other),
        }
    }
    out
}

fn visible_san(printed: &PrintedMove) -> String {
    if printed.piece.is_empty() {
        unfigured(&printed.san)
    } else {
        unfigured(&[&printed.piece[..], &printed.tail].concat())
    }
}

/// A move without check and assessment marks, castling in letters.
fn bare(san: &str) -> String {
    let marks = |c: char| "!?±∓⩲⩱∞→↑⇆∆⊙+#=-/".contains(c);
    san.trim_end_matches(marks).replace('0', "O")
}

/// Letters that can only mean one piece, for books without figurines, where the
/// letter is the only evidence. `C` is a knight wherever it is used. `S` is a
/// knight in German and a bishop in Czech, and is left out rather than guessed.
static FOREIGN_LETTERS: LazyLock<HashMap<&str, char>> = LazyLock::new(|| {
    let mut claims: HashMap<&str, Option<char>> = HashMap::new();
    for (_, letters) in PIECE_LETTERS.iter().filter(|(language, _)| *language != "en") {
        for (piece, letter) in PIECES.into_iter().zip(letters) {
            if letter.chars().count() == 1 && !letters_for("en").contains(letter) {
                let claim = claims.entry(letter).or_insert(Some(piece));
                *claim = claim.filter(|claimed| *claimed == piece);
            }
        }
    }
    claims.into_iter().filter_map(|(letter, piece)| Some((letter, piece?))).collect()
});

/// A move as SAN is read: English letters and no assessment.
///
/// The piece the markup declares is trusted over the text, because the text may
/// be in any language or drawn by a chess font.
fn plain_san(printed: &PrintedMove) -> String {
    let mut san = unfigured(&printed.san);
    let first = san.chars().next();
    if !printed.piece.is_empty() && first.is_some_and(|c| !pystr::is_digit(c)) {
        san = printed.piece.clone() + &unfigured(&printed.tail);
    } else if let Some(first) = first {
        let rest = &san[first.len_utf8()..];
        if let Some(piece) = FOREIGN_LETTERS.get(&san[..first.len_utf8()]) {
            san = format!("{piece}{rest}");
        }
    }
    let marks = |c: char| "!?±∓⩲⩱∞→↑⇆∆⊙+=-/".contains(c);
    match san.trim_end_matches(marks).trim_end_matches(pystr::is_space) {
        "" => san,
        plain => plain.into(),
    }
}
