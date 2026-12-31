"""Talking to one UCI engine.

The protocol and the process are in the core. What a session is there for:

* **the process outlives the call.** Starting Stockfish costs a hundred
  milliseconds and warming its hash costs more; analysing a sixty-move game
  one position per event-loop turn would pay that eighty times. A session is
  opened once and kept until something closes it.
* **every reply is JSON-shaped**, because the bridge hands it on as text.
* **nothing raises.** An engine that dies mid-game is a normal event — the user
  unplugged a drive, the binary was replaced by an update — and it has to
  arrive at the interface as a message, not as a traceback.

Scores are reported from **White's** point of view. Side-to-move scores are
what an engine emits and what a player thinks in, but comparing the position
before a move with the position after it means comparing across a change of
side. One convention, applied at the boundary, and the arithmetic downstream is
plain subtraction.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import atexit
import weakref
from dataclasses import asdict, dataclass, field
from typing import Any

from sigil_chess._core import call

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

#: Seconds an engine then gets to answer ``quit``, and how far past its clock a
#: search may run.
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
        """The same as python-chess has it. Never unlimited: an engine told to
        think with neither a clock nor a depth would not return."""
        import chess.engine

        return chess.engine.Limit(**call("engine.limit", {"limit": asdict(self)}))


def score_payload(pov_score) -> dict[str, Any]:
    """One python-chess ``PovScore`` as plain data, White's point of view.

    ``cp`` and ``mate`` are the readable pair — exactly one of them is set, the
    way an engine reports it. ``value`` is the number to do arithmetic with:
    centipawns, with mate folded in above every material score.
    """
    white = pov_score.white()
    return call(
        "engine.score_payload",
        {
            "cp": white.score(),
            "mate": white.mate(),
            "value": white.score(mate_score=MATE_VALUE),
        },
    )


class EngineSession:
    """A running engine, or the reason there is not one.

    The process belongs to the core and is known here by a number. It ends with
    :meth:`close`, or when the last reference to the session goes.
    """

    def __init__(self, options: Options, *, _id: int | None = None):
        self.options = options
        if _id is None:
            _id = call("engine.new_session", {"options": asdict(options)})
        self._id = _id
        weakref.finalize(self, call, "engine.release_session", {"id": _id})

    def _call(self, function: str, **arguments: Any) -> Any:
        return call(
            f"engine.{function}",
            {
                "id": self._id,
                "handshake_timeout": HANDSHAKE_TIMEOUT,
                "reply_timeout": REPLY_TIMEOUT,
                **arguments,
            },
        )

    # -- lifetime ----------------------------------------------------------

    @property
    def is_open(self) -> bool:
        return self._call("session_state")["is_open"]

    @property
    def error(self) -> str:
        """Why the engine last failed, or an empty string."""
        return self._call("session_state")["error"]

    @property
    def identity(self) -> dict[str, str]:
        """``name`` and ``author``, as the engine gave them."""
        return self._call("session_state")["identity"]

    @property
    def available_options(self) -> list[str]:
        return self._call("session_state")["available_options"]

    def open(self) -> bool:
        """Start the process and apply the options. False on any failure."""
        return self._call("open_session")

    def close(self) -> None:
        self._call("close_session")

    # -- analysis ----------------------------------------------------------

    def analyse(self, fen: str, limit: Limit, *, multipv: int | None = None) -> dict[str, Any]:
        """Evaluate one position.

        Returns ``{"ok": true, "lines": [...], ...}``, or ``{"ok": false,
        "error": ...}``. The reply carries the FEN it was asked about, because
        the caller driving a game one position per turn has to be able to tell
        a late answer from the current one.
        """
        return self._call(
            "analyse",
            fen=fen,
            limit=asdict(limit),
            multipv=self.options.multipv if multipv is None else multipv,
        )


# --------------------------------------------------------------------------
# The shared session
#
# One engine process for the whole application, and the one piece of state the
# core keeps: restarting Stockfish for each of the hundred and twenty positions
# in a game would spend more time launching processes than searching. The
# bridge uses the same one, so this object only stands for it.
# --------------------------------------------------------------------------

_session: EngineSession | None = None


def session(options: Options) -> EngineSession:
    """The running session, started or restarted if the options changed."""
    global _session
    number = call("engine.shared_session", {"options": asdict(options)})
    if _session is None or _session._id != number:
        _session = EngineSession(options, _id=number)
    # multipv is a per-call argument, so a change to it does not restart.
    _session.options.multipv = options.multipv
    return _session


def session_is_open(options: Options) -> bool:
    """True when :func:`session` would hand back an already running engine."""
    return call("engine.shared_session_is_open", {"options": asdict(options)})


def shut_down(engine) -> None:
    """End one engine: ask it to quit, and kill it if it will not."""
    engine.close()


@atexit.register
def close_session() -> None:
    """Shut the engine down. Safe to call when there is none."""
    global _session
    _session = None
    call("engine.close_shared_session")
