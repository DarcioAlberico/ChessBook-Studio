"""Talking to one UCI engine.

A thin layer over ``chess.engine``. It exists for three reasons python-chess
does not cover on its own:

* **the process outlives the call.** Starting Stockfish costs a hundred
  milliseconds and warming its hash costs more; analysing a sixty-move game
  one position per event-loop turn would pay that eighty times. A session is
  opened once and kept until something closes it.
* **every reply is JSON-shaped.** The bridge hands dictionaries to C++, so the
  conversion from ``PovScore`` and ``list[Move]`` happens here, once, rather
  than at each call site.
* **nothing raises.** An engine that dies mid-game is a normal event — the user
  unplugged a drive, the binary was replaced by an update — and it has to
  arrive at the interface as a message, not as a traceback.

Scores are reported from **White's** point of view. Side-to-move scores are
what an engine emits and what a player thinks in, but comparing the position
before a move with the position after it means comparing across a change of
side, and every sign error this code could have had lived in that conversion.
One convention, applied at the boundary, and the arithmetic downstream is
plain subtraction.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import contextlib
from dataclasses import dataclass, field
from typing import Any

__all__ = [
    "MATE_VALUE",
    "EngineSession",
    "Limit",
    "Options",
    "close_session",
    "score_payload",
    "session",
    "session_is_open",
    "shut_down",
]

#: What a mate is worth in centipawns for arithmetic. Mate in n comes out as
#: ``MATE_VALUE - n``, so a faster mate outranks a slower one and both outrank
#: any material advantage.
MATE_VALUE = 10000

#: Seconds an engine gets to start and answer the handshake.
HANDSHAKE_TIMEOUT = 10.0

#: Seconds an engine then gets to answer an option or ``quit``, and how far past
#: its clock a search may run.
REPLY_TIMEOUT = 10.0


@dataclass
class Options:
    """How to start the engine and what to tell it."""

    path: str = ""
    #: Arguments the binary needs, if any. Lc0 wants a weights file and a
    #: launcher script wants its script; without this those engines could only
    #: be used by wrapping them in a shell script, which is a poor thing to ask.
    args: list[str] = field(default_factory=list)
    threads: int = 0        #: 0 = leave the engine's default alone
    hash_mb: int = 0        #: 0 = same
    multipv: int = 1
    #: Extra ``setoption`` pairs, for engines with options we do not model.
    extra: dict[str, Any] = field(default_factory=dict)

    @property
    def command(self) -> str | list[str]:
        """What to hand ``popen_uci``."""
        return [self.path, *self.args] if self.args else self.path

    def key(self) -> tuple:
        """What makes two option sets the same running process."""
        return (
            self.path,
            tuple(self.args),
            self.threads,
            self.hash_mb,
            tuple(sorted((str(k), str(v)) for k, v in self.extra.items())),
        )

    @classmethod
    def from_dict(cls, data: dict[str, Any] | None) -> Options:
        data = data or {}
        return cls(
            path=str(data.get("path") or ""),
            args=[str(a) for a in data.get("args") or []],
            threads=int(data.get("threads") or 0),
            hash_mb=int(data.get("hash_mb") or 0),
            multipv=max(1, int(data.get("multipv") or 1)),
            extra=dict(data.get("extra") or {}),
        )


@dataclass
class Limit:
    """How long to think about one position."""

    movetime_ms: int = 500
    depth: int = 0          #: 0 = no depth limit
    nodes: int = 0          #: 0 = no node limit

    @classmethod
    def from_dict(cls, data: dict[str, Any] | None) -> Limit:
        data = data or {}
        return cls(
            movetime_ms=max(0, int(data.get("movetime_ms") or 0)),
            depth=max(0, int(data.get("depth") or 0)),
            nodes=max(0, int(data.get("nodes") or 0)),
        )

    def to_engine_limit(self):
        import chess.engine

        arguments: dict[str, Any] = {}
        if self.movetime_ms > 0:
            arguments["time"] = self.movetime_ms / 1000.0
        if self.depth > 0:
            arguments["depth"] = self.depth
        if self.nodes > 0:
            arguments["nodes"] = self.nodes
        if not arguments:
            # Neither a clock nor a depth: an engine told to think with no limit
            # never returns. Half a second is the roadmap's figure.
            arguments["time"] = 0.5
        return chess.engine.Limit(**arguments)


def score_payload(pov_score) -> dict[str, Any]:
    """One ``PovScore`` as plain data, White's point of view.

    ``cp`` and ``mate`` are the readable pair — exactly one of them is set, the
    way an engine reports it. ``value`` is the number to do arithmetic with:
    centipawns, with mate folded in above every material score.
    """
    white = pov_score.white()
    mate = white.mate()
    centipawns = white.score()
    value = white.score(mate_score=MATE_VALUE)
    return {
        "cp": None if centipawns is None else int(centipawns),
        "mate": None if mate is None else int(mate),
        "value": int(value if value is not None else 0),
        "text": _score_text(centipawns, mate),
    }


def _score_text(centipawns: int | None, mate: int | None) -> str:
    """How a book prints it: ``+1.24``, ``-0.35``, ``#5``, ``#-3``."""
    if mate is not None:
        return f"#{mate}" if mate > 0 else f"#-{abs(mate)}"
    if centipawns is None:
        return "0.00"
    return f"{centipawns / 100.0:+.2f}"


class EngineSession:
    """A running engine, or the reason there is not one.

    Not thread-safe, deliberately: the embedded interpreter is entered from the
    interface thread only (see ``ChessRoutines``), and a lock here would
    suggest otherwise.
    """

    def __init__(self, options: Options):
        self.options = options
        self.error = ""
        self.identity: dict[str, str] = {}
        self.available_options: list[str] = []
        self._engine = None

    # -- lifetime ----------------------------------------------------------

    @property
    def is_open(self) -> bool:
        return self._engine is not None

    def open(self) -> bool:
        """Start the process and apply the options. False on any failure."""
        if self._engine is not None:
            return True
        if not self.options.path:
            self.error = "no engine configured"
            return False

        try:
            import chess.engine
        except ImportError as exc:  # pragma: no cover - python-chess is required
            self.error = f"python-chess unavailable: {exc}"
            return False

        try:
            engine = chess.engine.SimpleEngine.popen_uci(
                self.options.command, timeout=HANDSHAKE_TIMEOUT
            )
        except Exception as exc:  # report, never raise
            self.error = f"{type(exc).__name__}: {exc}"
            return False

        engine.timeout = REPLY_TIMEOUT
        self._engine = engine
        self.identity = {str(k): str(v) for k, v in (engine.id or {}).items()}
        self.available_options = sorted(engine.options.keys())
        self._configure()
        self.error = ""
        return True

    def _configure(self) -> None:
        """Set the options this engine actually has.

        One at a time rather than in a single ``configure`` call: an engine
        without a Hash option would otherwise reject the Threads setting along
        with it, and the user would get a working engine running on one core
        with nothing said about why.
        """
        wanted: list[tuple[str, Any]] = []
        if self.options.threads > 0:
            wanted.append(("Threads", self.options.threads))
        if self.options.hash_mb > 0:
            wanted.append(("Hash", self.options.hash_mb))
        wanted += list(self.options.extra.items())

        for name, value in wanted:
            if name not in self.available_options:
                continue
            # An unusable option is not fatal.
            with contextlib.suppress(Exception):
                self._engine.configure({name: value})

    def close(self) -> None:
        engine, self._engine = self._engine, None
        if engine is not None:
            shut_down(engine)

    # -- analysis ----------------------------------------------------------

    def analyse(self, fen: str, limit: Limit, *, multipv: int | None = None) -> dict[str, Any]:
        """Evaluate one position.

        Returns ``{"ok": true, "lines": [...], ...}``, or ``{"ok": false,
        "error": ...}``. The reply carries the FEN it was asked about, because
        the caller driving a game one position per turn has to be able to tell
        a late answer from the current one.
        """
        import chess

        reply: dict[str, Any] = {"ok": False, "fen": fen, "lines": [], "error": ""}

        try:
            board = chess.Board(fen)
        except ValueError as exc:
            reply["error"] = f"not a position: {exc}"
            return reply

        # A finished game has nothing to search, and an engine asked to move in
        # one either refuses or returns a null move depending on which engine it
        # is. The answer is known without asking.
        outcome = board.outcome(claim_draw=False)
        if outcome is not None:
            reply.update(_terminal_reply(board, outcome))
            return reply

        if not self.open():
            reply["error"] = self.error
            return reply

        count = max(1, multipv if multipv is not None else self.options.multipv)
        try:
            import chess.engine

            # python-chess refuses to set an option the engine never declared,
            # so such an engine is asked for its one line.
            info = self._engine.analyse(
                board,
                limit.to_engine_limit(),
                multipv=count if "MultiPV" in self._engine.options else None,
            )
        except Exception as exc:  # a dead engine is a message
            self.close()
            self.error = f"{type(exc).__name__}: {exc}"
            reply["error"] = self.error
            return reply

        entries = info if isinstance(info, list) else [info]
        lines = [line for line in (_line_payload(board, one, index)
                                   for index, one in enumerate(entries)) if line]
        if not lines:
            reply["error"] = "the engine returned no line"
            return reply

        reply["ok"] = True
        reply["lines"] = lines
        reply["score"] = lines[0]["score"]
        reply["best_uci"] = lines[0]["pv_uci"][0] if lines[0]["pv_uci"] else ""
        reply["best_san"] = lines[0]["pv_san"][0] if lines[0]["pv_san"] else ""
        reply["depth"] = lines[0].get("depth", 0)
        reply["turn"] = "w" if board.turn == chess.WHITE else "b"
        reply["terminal"] = ""
        return reply


def _terminal_reply(board, outcome) -> dict[str, Any]:
    """The evaluation of a position where the game is already over."""
    import chess

    if outcome.winner is None:
        value, mate, centipawns = 0, None, 0
        text = "0.00"
    else:
        sign = 1 if outcome.winner == chess.WHITE else -1
        value, mate, centipawns = sign * MATE_VALUE, 0, None
        text = "#0"
    return {
        "ok": True,
        "lines": [],
        "score": {"cp": centipawns, "mate": mate, "value": value, "text": text},
        "best_uci": "",
        "best_san": "",
        "depth": 0,
        "turn": "w" if board.turn == chess.WHITE else "b",
        "terminal": outcome.termination.name.lower(),
        "error": "",
    }


def _line_payload(board, info, index: int) -> dict[str, Any] | None:
    """One ``InfoDict`` as plain data, with the variation in SAN."""
    score = info.get("score")
    if score is None:
        return None

    principal = list(info.get("pv") or [])
    replay = board.copy(stack=False)
    san: list[str] = []
    uci: list[str] = []
    for move in principal:
        if move not in replay.legal_moves:
            # Engines do report a stale PV under a hard node limit. Keeping the
            # legal prefix beats discarding a usable evaluation.
            break
        san.append(replay.san(move))
        uci.append(move.uci())
        replay.push(move)

    return {
        "multipv": int(info.get("multipv", index + 1)),
        "score": score_payload(score),
        "pv_uci": uci,
        "pv_san": san,
        "depth": int(info.get("depth") or 0),
        "seldepth": int(info.get("seldepth") or 0),
        "nodes": int(info.get("nodes") or 0),
        "nps": int(info.get("nps") or 0),
    }


# --------------------------------------------------------------------------
# The shared session
#
# One engine process for the whole application. The bridge is stateless by
# design everywhere else, and this is the deliberate exception: restarting
# Stockfish for each of the hundred and twenty positions in a game would spend
# more time launching processes than searching.
# --------------------------------------------------------------------------

_session: EngineSession | None = None


def session(options: Options) -> EngineSession:
    """The running session, started or restarted if the options changed."""
    global _session
    if _session is not None and _session.options.key() == options.key():
        # multipv is a per-call argument, so a change to it does not restart.
        _session.options.multipv = options.multipv
        return _session
    close_session()
    _session = EngineSession(options)
    return _session


def session_is_open(options: Options) -> bool:
    """True when :func:`session` would hand back an already running engine."""
    return (
        _session is not None
        and _session.is_open
        and _session.options.key() == options.key()
    )


def shut_down(engine) -> None:
    """End one engine: ask it to quit, and kill it if it will not.

    ``quit`` alone times out on a hung engine and leaves both the process and
    python-chess's non-daemon thread behind; ``close`` drops the transport,
    which kills the process.
    """
    _abandon_commands(engine.protocol)
    try:
        # A dead or hung engine fails to quit; it is closed below either way.
        with contextlib.suppress(Exception):
            engine.quit()
    finally:
        engine.close()


def _abandon_commands(protocol) -> None:
    """Forget the commands of an engine that is about to be shut down.

    Needed for python-chess 1.11: a search that timed out leaves a cancelled
    future behind, and reporting the process exit to it raises before the
    engine's thread is told to finish. Calls are synchronous, so by now nobody
    is waiting for an answer.
    """

    def forget() -> None:
        protocol.command = protocol.next_command = None

    # A loop that is already closed has nothing left to release.
    with contextlib.suppress(RuntimeError):
        protocol.loop.call_soon_threadsafe(forget)


def close_session() -> None:
    """Shut the engine down. Safe to call when there is none."""
    global _session
    if _session is not None:
        _session.close()
        _session = None
