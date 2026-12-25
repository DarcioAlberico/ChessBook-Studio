//! Engine processes that outlive a call.
//!
//! Starting Stockfish costs a hundred milliseconds and warming its hash costs
//! more; analysing a sixty-move game one position at a time would pay that
//! eighty times. So one session is shared by the whole application, opened
//! once and kept until something closes it.
//!
//! Nothing here fails: an engine that dies mid-game is a normal event -- the
//! user unplugged a drive, an update replaced the binary -- and arrives as a
//! message. Scores are White's. Comparing the position before a move with the
//! one after it would otherwise mean comparing across a change of side.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::process::Event;
use super::score::MATE_VALUE;
use super::uci::{Engine, Info, Limit};
use crate::board::Board;
use crate::error::Error;
use crate::json::{Get, Map, Value, json, text_of};

/// How to start an engine and what to tell it.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub path: String,
    /// Lc0 wants a weights file and a launcher script wants its script.
    pub args: Vec<String>,
    /// 0 leaves the engine's default alone, here and in `hash_mb`.
    pub threads: i64,
    pub hash_mb: i64,
    /// More options to set, for engines with some we do not model.
    pub extra: Map<String, Value>,
}

impl Options {
    pub fn from_value(data: &Value) -> Options {
        Options {
            path: data.text("path"),
            args: data.texts("args"),
            threads: data.integer("threads", 0),
            hash_mb: data.integer("hash_mb", 0),
            extra: data.entries("extra"),
        }
    }

    /// Whether one running process serves both.
    fn same_process(&self, other: &Options) -> bool {
        let extra = |options: &Options| {
            let mut pairs: Vec<_> =
                options.extra.iter().map(|(name, value)| (name.clone(), text_of(value))).collect();
            pairs.sort_unstable();
            pairs
        };
        (&self.path, &self.args, self.threads, self.hash_mb)
            == (&other.path, &other.args, other.threads, other.hash_mb)
            && extra(self) == extra(other)
    }
}

/// How long an engine is waited for.
#[derive(Clone, Copy, Debug)]
pub struct Patience {
    /// To start and answer the handshake.
    pub handshake: Duration,
    /// To answer `quit`, and how far past its clock a search may run.
    pub reply: Duration,
}

impl Patience {
    /// Reads `handshake_timeout` and `reply_timeout`, in seconds.
    pub fn from_value(data: &Value) -> Patience {
        Patience {
            handshake: seconds(data.number("handshake_timeout", 10.0)),
            reply: seconds(data.number("reply_timeout", 10.0)),
        }
    }
}

/// A duration from any number: none is negative, and too long is for ever.
pub fn seconds(count: f64) -> Duration {
    Duration::try_from_secs_f64(count.max(0.0)).unwrap_or(Duration::MAX)
}

/// How a failure is told to the user.
pub fn describe(error: &Error) -> String {
    format!("{}: {}", error.kind, error.message)
}

#[derive(Default)]
struct State {
    engine: Option<Engine>,
    error: String,
    identity: Map<String, Value>,
    option_names: Vec<String>,
}

/// One engine, or the reason there is not one.
pub struct Session {
    pub id: u64,
    options: Options,
    state: Mutex<State>,
    /// Ends whatever the engine is doing, without waiting for `state`.
    interrupt: Mutex<Option<Sender<Event>>>,
}

/// A call that panicked leaves nothing half done that matters here.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Session {
    pub fn new(options: Options) -> Arc<Session> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Arc::new(Session {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            options,
            state: Mutex::default(),
            interrupt: Mutex::default(),
        })
    }

    pub fn is_open(&self) -> bool {
        lock(&self.state).engine.is_some()
    }

    pub fn identity(&self) -> Value {
        Value::Object(lock(&self.state).identity.clone())
    }

    pub fn to_value(&self) -> Value {
        let state = lock(&self.state);
        json!({
            "is_open": state.engine.is_some(),
            "error": state.error,
            "identity": state.identity,
            "available_options": state.option_names,
        })
    }

    /// Starts the process and applies the options. False on any failure.
    pub fn open(&self, patience: Patience) -> bool {
        self.engine(&mut lock(&self.state), patience).is_some()
    }

    fn engine<'a>(&self, state: &'a mut State, patience: Patience) -> Option<&'a mut Engine> {
        if state.engine.is_none() {
            match self.start(patience) {
                Ok(engine) => {
                    state.identity = engine.identity.clone();
                    state.option_names = engine.option_names();
                    state.error.clear();
                    state.engine = Some(engine);
                }
                Err(error) => state.error = error,
            }
        }
        state.engine.as_mut()
    }

    fn start(&self, patience: Patience) -> Result<Engine, String> {
        let Options { path, args, threads, hash_mb, extra } = &self.options;
        if path.is_empty() {
            return Err("no engine configured".into());
        }
        let queue = mpsc::channel();
        *lock(&self.interrupt) = Some(queue.0.clone());
        let mut engine = Engine::start(path, args, patience.handshake, patience.reply, queue)
            .map_err(|error| describe(&error))?;

        let names = engine.option_names();
        let numbers = [("Threads", *threads), ("Hash", *hash_mb)];
        let numbers = numbers.into_iter().filter(|(_, number)| *number > 0);
        let wanted = numbers.map(|(name, number)| (name, json!(number)));
        let extra = extra.iter().map(|(name, value)| (name.as_str(), value.clone()));
        for (name, value) in wanted.chain(extra) {
            // One at a time, and only those it has: an engine without a Hash
            // option would otherwise lose the Threads setting along with it.
            if names.iter().any(|known| known == name) {
                let _ = engine.configure(name, &value);
            }
        }
        Ok(engine)
    }

    /// Ends the engine, also in the middle of a search on another thread.
    pub fn close(&self) {
        if let Some(interrupt) = lock(&self.interrupt).take() {
            let _ = interrupt.send(Event::Closed);
        }
        let engine = lock(&self.state).engine.take();
        if let Some(engine) = engine {
            engine.shut_down();
        }
    }

    /// Evaluates one position, reporting up to `lines` lines.
    ///
    /// The reply carries the FEN it was asked about, because a caller driving a
    /// game one position at a time has to tell a late answer from the current.
    pub fn analyse(&self, fen: &str, limit: Limit, lines: i64, patience: Patience) -> Value {
        let refusal = |error: String| json!({"ok": false, "fen": fen, "lines": [], "error": error});
        let board = match Board::from_fen(fen) {
            Ok(board) => board,
            Err(error) => return refusal(format!("not a position: {}", error.message)),
        };
        let turn = if board.turn.is_white() { "w" } else { "b" };

        // A finished game has nothing to search, and an engine asked to move in
        // one refuses or answers with a null move, depending on the engine.
        if let Some(ending) = termination(&board) {
            let mated = ending == "checkmate";
            let winner = if board.turn.is_white() { -1 } else { 1 };
            let score = if mated {
                json!({"cp": null, "mate": 0, "value": winner * MATE_VALUE, "text": "#0"})
            } else {
                json!({"cp": 0, "mate": null, "value": 0, "text": "0.00"})
            };
            return json!({
                "ok": true, "fen": fen, "lines": [], "error": "", "score": score,
                "best_uci": "", "best_san": "", "depth": 0, "turn": turn, "terminal": ending,
            });
        }

        let mut state = lock(&self.state);
        let Some(engine) = self.engine(&mut state, patience) else {
            return refusal(state.error.clone());
        };
        // An engine without the option is asked for its one line.
        let lines = engine.has_multipv().then_some(lines.max(1));
        let infos = match engine.analyse(&board, limit, lines) {
            Ok(infos) => infos,
            Err(error) => {
                if let Some(engine) = state.engine.take() {
                    engine.shut_down();
                }
                state.error = describe(&error);
                return refusal(state.error.clone());
            }
        };
        drop(state);

        let lines: Vec<Value> = infos
            .iter()
            .enumerate()
            .filter_map(|(at, info)| line_value(&board, info, at))
            .collect();
        let Some(best) = lines.first() else {
            return refusal("the engine returned no line".into());
        };
        let first = |key: &str| best[key].get(0).cloned().unwrap_or_else(|| "".into());
        json!({
            "ok": true, "fen": fen, "lines": lines, "error": "", "score": best["score"],
            "best_uci": first("pv_uci"), "best_san": first("pv_san"), "depth": best["depth"],
            "turn": turn, "terminal": "",
        })
    }
}

/// Why the game is over, if it is.
fn termination(board: &Board) -> Option<&'static str> {
    if board.is_checkmate() {
        Some("checkmate")
    } else if board.is_insufficient_material() {
        Some("insufficient_material")
    } else if !board.has_legal_moves() {
        Some("stalemate")
    } else {
        (board.halfmove_clock >= 150).then_some("seventyfive_moves")
    }
}

/// One reported line as plain data, with the variation in SAN.
fn line_value(board: &Board, info: &Info, index: usize) -> Option<Value> {
    let score = info.score?;
    let mut replay = *board;
    let (mut san, mut uci) = (Vec::new(), Vec::new());
    for &mv in info.pv.iter().flatten() {
        // Engines do report a stale line under a hard node limit. Keeping the
        // legal prefix beats discarding a usable evaluation.
        if !replay.is_legal(mv) {
            break;
        }
        san.push(replay.san(mv).ok()?);
        uci.push(mv.uci());
        replay.push(mv).ok()?;
    }
    Some(json!({
        "multipv": info.multipv.unwrap_or(index as i64 + 1),
        "score": score.to_value(),
        "pv_uci": uci,
        "pv_san": san,
        "depth": info.depth.unwrap_or(0),
        "seldepth": info.seldepth.unwrap_or(0),
        "nodes": info.nodes.unwrap_or(0),
        "nps": info.nps.unwrap_or(0),
    }))
}

// -- The shared session ------------------------------------------------------

static SHARED: Mutex<Option<Arc<Session>>> = Mutex::new(None);

/// The running session, or a new one if the options changed.
pub fn shared(options: Options) -> Arc<Session> {
    if let Some(session) = current(&options) {
        return session;
    }
    close_shared();
    let session = Session::new(options);
    *lock(&SHARED) = Some(session.clone());
    session
}

/// The shared session, if it is the one these options ask for.
fn current(options: &Options) -> Option<Arc<Session>> {
    lock(&SHARED).as_ref().filter(|session| session.options.same_process(options)).cloned()
}

/// True when `shared` would give back an engine that is already running.
pub fn shared_is_open(options: &Options) -> bool {
    current(options).is_some_and(|session| session.is_open())
}

/// Ends the shared engine. Safe when there is none.
pub fn close_shared() {
    let session = lock(&SHARED).take();
    if let Some(session) = session {
        session.close();
    }
}

// -- Sessions held from outside ----------------------------------------------

/// Sessions a binding holds by number, until it releases them.
static HELD: LazyLock<Mutex<HashMap<u64, Arc<Session>>>> = LazyLock::new(Mutex::default);

pub fn hold(session: Arc<Session>) -> u64 {
    let id = session.id;
    lock(&HELD).insert(id, session);
    id
}

pub fn held(id: u64) -> Option<Arc<Session>> {
    lock(&HELD).get(&id).cloned()
}

/// Lets go of a session. Its engine ends with it, unless it is the shared one.
pub fn release(id: u64) {
    let session = lock(&HELD).remove(&id);
    drop(session);
}
