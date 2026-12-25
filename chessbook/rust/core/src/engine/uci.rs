//! The Universal Chess Interface, from the program's side.
//!
//! A port of the part of python-chess's `chess.engine` that analysing a
//! position takes (GPL-3.0-or-later, (C) Niklas Fiekas): which options are set
//! when, how a line of output is read, and what each failure is called.

use std::sync::LazyLock;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use regex::Regex;

use super::process::{Event, Process};
use super::score::Score;
use crate::board::{Board, Move, STARTING_FEN, square_name};
use crate::error::{Error, Result};
use crate::json::{Get, Map, Value, integer_of, json, text_of, truthy};
use crate::pystr;

/// Set by the client itself, never by configuration.
const MANAGED_OPTIONS: [&str; 4] = ["uci_chess960", "uci_variant", "multipv", "ponder"];

/// More lines than any position has moves. An index beyond this is garbage.
const MAX_LINES: usize = 1000;

fn engine_error(message: impl Into<String>) -> Error {
    Error::new("EngineError", message)
}

/// When to stop thinking about one position. Zero is no limit.
#[derive(Clone, Copy, Debug)]
pub struct Limit {
    pub movetime_ms: i64,
    pub depth: i64,
    pub nodes: i64,
}

impl Limit {
    /// Neither a clock nor a depth: an engine told to think with no limit
    /// never returns, so it gets half a second.
    pub fn from_value(data: &Value) -> Limit {
        let read = |key: &str| data.integer(key, 0).max(0);
        let limit =
            Limit { movetime_ms: read("movetime_ms"), depth: read("depth"), nodes: read("nodes") };
        if (limit.movetime_ms, limit.depth, limit.nodes) == (0, 0, 0) {
            return Limit { movetime_ms: 500, ..limit };
        }
        limit
    }

    /// As `chess.engine.Limit` takes them: seconds, and only what is set.
    pub fn to_value(self) -> Value {
        let mut data = json!({});
        if self.movetime_ms > 0 {
            data["time"] = json!(self.movetime_ms as f64 / 1000.0);
        }
        for (key, value) in [("depth", self.depth), ("nodes", self.nodes)] {
            if value > 0 {
                data[key] = json!(value);
            }
        }
        data
    }

    fn command(self) -> String {
        let terms = [("depth", self.depth), ("nodes", self.nodes), ("movetime", self.movetime_ms)];
        let mut line = String::from("go");
        for (word, value) in terms.into_iter().filter(|(_, value)| *value > 0) {
            line += &format!(" {word} {value}");
        }
        line
    }

    /// Only a search with a clock can be overdue; one with a depth takes what
    /// it takes.
    fn deadline(self, patience: Duration) -> Option<Instant> {
        if self.movetime_ms == 0 {
            return None;
        }
        let search = Duration::from_millis(self.movetime_ms.unsigned_abs());
        Instant::now().checked_add(patience)?.checked_add(search)
    }
}

/// An option as the engine declared it.
#[derive(Clone, Debug)]
struct EngineOption {
    name: String,
    kind: String,
    min: Option<i64>,
    max: Option<i64>,
    var: Vec<String>,
}

impl EngineOption {
    /// Reads what follows the word `option`; gives the default beside it.
    fn declared(text: &str) -> Result<(EngineOption, Value)> {
        static KEYWORDS: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"[\s\x1c-\x1f]*(\bname\b|\btype\b|\bdefault\b|\bmin\b|\bmax\b|\bvar\b)[\s\x1c-\x1f]*",
            )
            .expect("a valid pattern")
        });
        let text = pystr::strip(text);
        let mut pieces = Vec::new();
        let mut end = 0;
        for found in KEYWORDS.captures_iter(text) {
            let whole = found.get_match();
            pieces
                .extend([&text[end..whole.start()], found.get(1).map_or("", |word| word.as_str())]);
            end = whole.end();
        }
        pieces.push(&text[end..]);

        // A keyword opens its field once. Seen again it is part of a value,
        // because names and values may contain any of these words.
        let mut parts =
            IndexMap::from(["name", "type", "default", "min", "max"].map(|key| (key, "")));
        let mut var = Vec::new();
        let mut current = None;
        for piece in pieces {
            if piece == "var" || parts.get(piece).is_some_and(|value| value.is_empty()) {
                current = Some(piece);
            } else if current == Some("var") {
                var.push(piece.to_string());
            } else if let Some(slot) = current.and_then(|key| parts.get_mut(key)) {
                *slot = piece;
            }
        }
        let option = EngineOption {
            name: parts["name"].into(),
            kind: parts["type"].into(),
            min: pystr::int(parts["min"]),
            max: pystr::int(parts["max"]),
            var,
        };
        let default = option.parse(&parts["default"].into())?;
        Ok((option, default))
    }

    /// The value as this option takes it. Null means there is none to send.
    fn parse(&self, value: &Value) -> Result<Value> {
        let name = || pystr::repr(&self.name);
        match self.kind.as_str() {
            "check" if !truthy(value) => Ok(value.clone()),
            "check" => Ok(Value::Bool(value != "false")),
            "spin" => {
                let number = integer_of(value).ok_or_else(|| {
                    let got = value.as_str().map_or_else(|| text_of(value), pystr::repr);
                    engine_error(format!("expected integer for spin option {}, got: {got}", name()))
                })?;
                let bound = |word: &str, limit: i64| {
                    engine_error(format!(
                        "expected value for option {} to be at {word} {limit}, got: {number}",
                        name()
                    ))
                };
                match (self.min, self.max) {
                    (Some(min), _) if number < min => Err(bound("least", min)),
                    (_, Some(max)) if max < number => Err(bound("most", max)),
                    _ => Ok(number.into()),
                }
            }
            "combo" => {
                let text = text_of(value);
                if self.var.contains(&text) {
                    return Ok(text.into());
                }
                let available = if self.var.is_empty() { "-".into() } else { self.var.join(", ") };
                Err(engine_error(format!(
                    "invalid value for combo option {}, got: {text} (available: {available})",
                    name()
                )))
            }
            "button" | "reset" | "save" => Ok(Value::Null),
            "string" | "file" | "path" => {
                let text = text_of(value);
                if text.contains(['\n', '\r']) {
                    return Err(engine_error(format!(
                        "invalid line-break in string option {}: {}",
                        name(),
                        pystr::repr(&text)
                    )));
                }
                Ok(text.into())
            }
            other => Err(engine_error(format!("unknown option type: {}", pystr::repr(other)))),
        }
    }
}

/// `==` as Python has it: `True`, `1` and `1.0` are one value.
fn same(a: &Value, b: &Value) -> bool {
    let number = |value: &Value| match value {
        Value::Bool(flag) => Some(f64::from(u8::from(*flag))),
        other => other.as_f64(),
    };
    match (number(a), number(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

/// What the engine reported about one line of play, the latest of each.
#[derive(Clone, Debug, Default)]
pub struct Info {
    pub multipv: Option<i64>,
    pub score: Option<Score>,
    pub pv: Option<Vec<Move>>,
    pub depth: Option<i64>,
    pub seldepth: Option<i64>,
    pub nodes: Option<i64>,
    pub nps: Option<i64>,
}

impl Info {
    /// Reads what follows the word `info`. Scores are turned to White's side.
    ///
    /// A field that does not parse is left out and the rest is still read.
    fn parse(line: &str, root: &Board) -> Info {
        let mut info = Info::default();
        let mut rest = line;
        let mut next = || {
            let (token, tail) = next_token(rest);
            rest = tail;
            (token, tail)
        };
        loop {
            let (parameter, tail) = next();
            match parameter {
                "" | "string" => return info,
                "depth" => update(&mut info.depth, pystr::int(next().0)),
                "seldepth" => update(&mut info.seldepth, pystr::int(next().0)),
                "nodes" => update(&mut info.nodes, pystr::int(next().0)),
                "nps" => update(&mut info.nps, pystr::int(next().0)),
                "multipv" => update(&mut info.multipv, pystr::int(next().0)),
                // Values that could be taken for a parameter are stepped over.
                "currmovenumber" | "hashfull" | "tbhits" | "cpuload" | "time" | "ebf"
                | "currmove" | "currline" | "refutation" => {
                    next();
                }
                "wdl" => (0..3).for_each(|_| _ = next()),
                "score" => {
                    // `lowerbound` or `upperbound` may follow, and means nothing
                    // as a parameter either.
                    let kind = next().0;
                    let value = pystr::int(next().0);
                    let score = value.and_then(|value| match kind {
                        "cp" => Some(Score::Cp(value)),
                        "mate" => Some(Score::Mate(value)),
                        _ => None,
                    });
                    update(
                        &mut info.score,
                        score.map(|score| if root.turn.is_white() { score } else { -score }),
                    );
                }
                "pv" => {
                    // The moves are read again as parameters, and none is one.
                    if let Some(moves) = variation(root, tail) {
                        info.pv = Some(moves);
                    }
                }
                _ => {}
            }
        }
    }

    fn merge(&mut self, newer: Info) {
        update(&mut self.multipv, newer.multipv);
        update(&mut self.score, newer.score);
        update(&mut self.pv, newer.pv);
        update(&mut self.depth, newer.depth);
        update(&mut self.seldepth, newer.seldepth);
        update(&mut self.nodes, newer.nodes);
        update(&mut self.nps, newer.nps);
    }
}

fn update<T>(slot: &mut Option<T>, newer: Option<T>) {
    if newer.is_some() {
        *slot = newer;
    }
}

/// The moves `text` begins with; `None` if one of them cannot be played.
fn variation(root: &Board, text: &str) -> Option<Vec<Move>> {
    let mut board = *root;
    let mut moves = Vec::new();
    let mut rest = text;
    loop {
        let (token, tail) = next_token(rest);
        if !looks_like_a_move(token) {
            return Some(moves);
        }
        moves.push(board.push_uci(token).ok()?);
        rest = tail;
    }
}

fn looks_like_a_move(token: &str) -> bool {
    fn square(text: &[u8]) -> bool {
        matches!(text, [b'a'..=b'h', b'1'..=b'8', ..])
    }
    let text = token.as_bytes();
    let drop = matches!(text, [b'P' | b'N' | b'B' | b'R' | b'Q' | b'K', b'@', target @ ..] if square(target));
    token == "0000" || drop || (square(text) && square(&text[2..]))
}

/// The first word, and what follows it.
fn next_token(line: &str) -> (&str, &str) {
    let line = line.trim_start_matches(pystr::is_space);
    let (token, rest) = line.split_once(pystr::is_space).unwrap_or((line, ""));
    (token, rest.trim_start_matches(pystr::is_space))
}

/// A running engine that answered the handshake.
pub struct Engine {
    process: Process,
    /// `name` and `author`, as it gave them.
    pub identity: Map<String, Value>,
    /// Declared options by lower-case name: UCI names ignore case.
    options: IndexMap<String, EngineOption>,
    /// What the engine was last told, and what it is to be told before every
    /// search, in case a search changed it.
    config: IndexMap<String, Value>,
    target: IndexMap<String, (String, Value)>,
    board: Board,
    first_game: bool,
    patience: Duration,
}

impl Engine {
    /// Starts an engine that has `handshake` to introduce itself, and later
    /// `patience` to answer anything else.
    pub fn start(
        path: &str,
        args: &[String],
        handshake: Duration,
        patience: Duration,
        (report, events): (Sender<Event>, Receiver<Event>),
    ) -> Result<Engine> {
        let mut engine = Engine {
            process: Process::spawn(path, args, report, events)?,
            identity: Map::new(),
            options: IndexMap::new(),
            config: IndexMap::new(),
            target: IndexMap::new(),
            board: Board::default(),
            first_game: true,
            patience,
        };
        engine.introduce(Instant::now().checked_add(handshake))?;
        Ok(engine)
    }

    fn introduce(&mut self, deadline: Option<Instant>) -> Result<()> {
        self.process.send("uci");
        loop {
            let line = self.process.line(deadline)?;
            if pystr::strip(&line) == "uciok" {
                return Ok(());
            }
            match next_token(&line) {
                ("option", rest) => {
                    let (option, default) = EngineOption::declared(rest)?;
                    self.declare(option, default);
                }
                ("id", rest) => {
                    let (key, value) = next_token(rest);
                    self.identity.insert(key.into(), pystr::strip(value).into());
                }
                _ => {}
            }
        }
    }

    fn declare(&mut self, option: EngineOption, default: Value) {
        let key = option.name.to_lowercase();
        if !default.is_null() {
            self.config.insert(key.clone(), default.clone());
            if !MANAGED_OPTIONS.contains(&key.as_str()) && key != "uci_analysemode" {
                self.target.insert(key.clone(), (option.name.clone(), default));
            }
        }
        self.options.insert(key, option);
    }

    /// The names of its options, sorted.
    pub fn option_names(&self) -> Vec<String> {
        let mut names: Vec<_> = self.options.values().map(|option| option.name.clone()).collect();
        names.sort_unstable();
        names
    }

    /// Every search needs several lines, which only some engines can give.
    pub fn has_multipv(&self) -> bool {
        self.options.contains_key("multipv")
    }

    /// Sets an option for good.
    pub fn configure(&mut self, name: &str, value: &Value) -> Result<()> {
        self.process.settle()?;
        if MANAGED_OPTIONS.contains(&name.to_lowercase().as_str()) {
            return Err(engine_error(format!("cannot set {name} which is automatically managed")));
        }
        self.set_option(name, value)?;
        self.restore_options(Some(name))?;
        if !value.is_null() {
            self.target.insert(name.to_lowercase(), (name.into(), value.clone()));
        }
        Ok(())
    }

    fn restore_options(&mut self, except: Option<&str>) -> Result<()> {
        let wanted: Vec<_> = self
            .target
            .values()
            .filter(|(name, _)| Some(name.as_str()) != except)
            .cloned()
            .collect();
        wanted.iter().try_for_each(|(name, value)| self.set_option(name, value))
    }

    /// Tells the engine, unless it knows already.
    fn set_option(&mut self, name: &str, value: &Value) -> Result<()> {
        let key = name.to_lowercase();
        let option = self
            .options
            .get(&key)
            .ok_or_else(|| engine_error(format!("engine does not support option {name}")))?;
        let value = option.parse(value)?;
        if !value.is_null() && self.config.get(&key).is_some_and(|known| same(known, &value)) {
            return Ok(());
        }
        // The opponent's name goes out with `ucinewgame`.
        if name != "UCI_Opponent" {
            let text = match &value {
                Value::Null => String::new(),
                Value::Bool(flag) => format!(" value {flag}"),
                other => format!(" value {}", text_of(other)),
            };
            self.process.send(&format!("setoption name {name}{text}"));
        }
        self.config.insert(key, value);
        Ok(())
    }

    /// Sets `name` if the engine has it.
    fn manage(&mut self, name: &str, value: Value) -> Result<()> {
        if self.options.contains_key(&name.to_lowercase()) {
            self.set_option(name, &value)?;
        }
        Ok(())
    }

    /// Searches a position. The best `lines` are reported, or one entry when
    /// it is not given.
    pub fn analyse(
        &mut self,
        board: &Board,
        limit: Limit,
        lines: Option<i64>,
    ) -> Result<Vec<Info>> {
        self.process.settle()?;
        let deadline = limit.deadline(self.patience);

        self.manage("Ponder", false.into())?;
        if !self.target.contains_key("uci_analysemode") {
            self.manage("UCI_AnalyseMode", true.into())?;
        }
        self.manage("MultiPV", lines.unwrap_or(1).into())?;
        self.restore_options(None)?;

        let mut searching = !self.first_game;
        if self.first_game {
            self.new_game();
        } else {
            self.search(board, limit)?;
        }

        let mut infos = vec![Info::default()];
        // Once the engine named a move that cannot be played nothing it says
        // is heard any more, and the search ends by its deadline.
        let mut deaf = false;
        loop {
            let line = self.process.line(deadline).map_err(|error| match error.kind {
                "TimeoutError" => {
                    self.process.send("stop");
                    error
                }
                "EngineTerminatedError" if deaf || !searching => Error::new("CancelledError", ""),
                _ => error,
            })?;
            if deaf {
                continue;
            }
            match next_token(&line) {
                ("info", rest) => collect(&mut infos, Info::parse(rest, &self.board)),
                ("bestmove", _) if !searching => {
                    return Err(engine_error("was not searching, but engine sent bestmove"));
                }
                ("bestmove", rest) => {
                    if is_playable(&self.board, rest) {
                        infos.truncate(if lines.is_some() { MAX_LINES } else { 1 });
                        return Ok(infos);
                    }
                    deaf = true;
                }
                _ if !searching && pystr::strip(&line) == "readyok" => {
                    self.search(board, limit)?;
                    searching = true;
                }
                _ => {}
            }
        }
    }

    fn new_game(&mut self) {
        self.process.send("ucinewgame");
        let known = self.config.get("uci_opponent").filter(|value| truthy(value));
        let opponent = known.or(self.target.get("uci_opponent").map(|(_, value)| value));
        if let Some(opponent) = opponent.filter(|value| truthy(value)) {
            let line = format!("setoption name UCI_Opponent value {}", text_of(opponent));
            self.process.send(&line);
        }
        self.first_game = false;
        self.process.send("isready");
    }

    fn search(&mut self, board: &Board, limit: Limit) -> Result<()> {
        self.manage("UCI_Variant", "chess".into())?;
        self.manage("UCI_Chess960", false.into())?;
        // The en passant square is always given here, unlike in `Board::fen`,
        // which gives it only when a pawn can take.
        let fen = format!(
            "{} {} {} {} {} {}",
            board.board_fen(),
            if board.turn.is_white() { 'w' } else { 'b' },
            board.castling_xfen(),
            board.ep_square.map_or_else(|| "-".into(), square_name),
            board.halfmove_clock,
            board.fullmove_number,
        );
        self.process.send(&if fen == STARTING_FEN {
            "position startpos".into()
        } else {
            format!("position fen {fen}")
        });
        self.board = *board;
        self.process.send(&limit.command());
        Ok(())
    }

    /// Asks the engine to quit, and kills it if it will not.
    pub fn shut_down(mut self) {
        self.process.send("quit");
        self.process.wait(self.patience);
    }
}

/// Files `info` under the line it is about, the first if it names none.
fn collect(infos: &mut Vec<Info>, info: Info) {
    let number = info.multipv.unwrap_or(1);
    // Counted from the end when not positive, as Python indexes.
    let index = if number > 0 { number - 1 } else { infos.len() as i64 + number - 1 };
    let Ok(index) = usize::try_from(index) else { return };
    if index >= MAX_LINES {
        return;
    }
    if index >= infos.len() {
        infos.resize_with(index + 1, Info::default);
    }
    infos[index].merge(info);
}

/// Whether a `bestmove` names a legal move, or says there is none.
fn is_playable(board: &Board, rest: &str) -> bool {
    match next_token(rest).0 {
        "" | "(none)" | "NULL" => true,
        // AnMon 5.75 names the promotion piece in upper case.
        uci => board.parse_uci(&uci.to_lowercase()).is_ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_option_may_have_keywords_and_spaces_in_its_values() {
        let (option, default) =
            EngineOption::declared(" name Skill Level type spin default 20 min 0 max 20").unwrap();
        assert_eq!(
            (option.name.as_str(), option.min, option.max),
            ("Skill Level", Some(0), Some(20))
        );
        assert_eq!(default, 20);
        assert_eq!(option.parse(&json!("7")), Ok(json!(7)));
        assert_eq!(
            option.parse(&json!(99)).unwrap_err().message,
            "expected value for option 'Skill Level' to be at most 20, got: 99"
        );

        let (option, _) =
            EngineOption::declared("name Style type combo default Risky var Solid var Risky")
                .unwrap();
        assert_eq!(option.var, ["Solid", "Risky"]);
        assert!(option.parse(&json!("Mild")).is_err());

        let (option, default) = EngineOption::declared("name Clear Hash type button").unwrap();
        assert_eq!((option.name.as_str(), default), ("Clear Hash", Value::Null));
    }

    #[test]
    fn an_info_line_is_read_for_white() {
        let mut board = Board::default();
        board.push_san("e4").unwrap();
        let info = Info::parse(
            "depth 12 seldepth x multipv 2 score cp 35 lowerbound time 9 nodes 1000 pv e7e5 g1f3",
            &board,
        );
        assert_eq!((info.depth, info.seldepth, info.multipv), (Some(12), None, Some(2)));
        assert_eq!(info.score, Some(Score::Cp(-35)));
        assert_eq!(info.pv.map(|moves| moves.len()), Some(2));

        let info = Info::parse("score mate 3 pv e2e4 string depth 99", &board);
        assert_eq!(info.score, Some(Score::Mate(-3)));
        assert!(info.pv.is_none() && info.depth.is_none(), "an illegal line and free text");
    }

    #[test]
    fn a_line_is_updated_and_not_replaced() {
        let mut infos = vec![Info::default()];
        let board = Board::default();
        for line in
            ["depth 1 score cp 10", "depth 2", "multipv 3 depth 5", "multipv 999999999 depth 1"]
        {
            collect(&mut infos, Info::parse(line, &board));
        }
        assert_eq!(infos.len(), 3);
        assert_eq!((infos[0].depth, infos[0].score), (Some(2), Some(Score::Cp(10))));
        assert_eq!(infos[2].depth, Some(5));
    }

    #[test]
    fn a_search_always_has_an_end() {
        let limit = |data: Value| Limit::from_value(&data).command();
        assert_eq!(limit(json!({})), "go movetime 500");
        assert_eq!(limit(json!({"movetime_ms": 0, "depth": 9})), "go depth 9");
        assert_eq!(limit(json!({"movetime_ms": 50, "nodes": 7})), "go nodes 7 movetime 50");
    }

    #[test]
    fn a_program_that_is_not_there_is_a_message() {
        let wait = Duration::from_secs(1);
        let queue = std::sync::mpsc::channel();
        let error = Engine::start("./no/such/engine", &[], wait, wait, queue).err().unwrap();
        assert_eq!(error.kind, "FileNotFoundError");
    }
}
