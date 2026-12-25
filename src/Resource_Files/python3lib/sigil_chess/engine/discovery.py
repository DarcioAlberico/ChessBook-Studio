"""Finding a UCI engine on this machine.

Stockfish is **not** bundled. It is GPLv3 and could be, but a multi-platform
binary set weighs more than everything else this program ships put together,
and most of the people who want engine analysis already have one. So the
program looks for one instead, in this order:

1. the path the user configured, if any;
2. ``PATH`` — a package manager put it there;
3. the places installers actually use, per platform;
4. ``~/.chessbook/engines/`` — where a user can drop a binary they downloaded.

A candidate is only reported once it has answered a UCI handshake, so the list
never contains a file that merely has the right name. That costs about a tenth
of a second per candidate, which is why the answer is cached: the interface
asks "is there an engine" every time the chess menu opens.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from sigil_chess._core import call
from sigil_chess.engine import uci

__all__ = [
    "Candidate",
    "clear_cache",
    "find_engines",
    "probe",
    "user_engine_dir",
]


#: How long to wait for a handshake before deciding this is not an engine.
#: A UCI engine answers in milliseconds; anything that does not answer in five
#: seconds is a file that happens to be named like one.
PROBE_TIMEOUT = 5.0


@dataclass
class Candidate:
    """One engine binary, and what it said about itself."""

    path: str
    #: Arguments the binary needs. Empty for everything that is simply an
    #: executable; Lc0 wants a weights file, and a launcher script wants its
    #: script. A candidate probed without them would be reported as broken.
    args: list[str] = field(default_factory=list)
    #: ``configured`` | ``path`` | ``installed`` | ``user`` — where it was found.
    source: str = "path"
    name: str = ""
    author: str = ""
    ok: bool = False
    error: str = ""
    #: Option names the engine declared, so the interface offers Threads and
    #: Hash only to engines that have them.
    options: list[str] = field(default_factory=list)

    @property
    def display_name(self) -> str:
        return self.name or Path(self.path).stem

    def to_dict(self) -> dict[str, Any]:
        return {
            "path": self.path,
            "args": list(self.args),
            "source": self.source,
            "name": self.name,
            "display_name": self.display_name,
            "author": self.author,
            "ok": self.ok,
            "error": self.error,
            "options": list(self.options),
        }


def user_engine_dir() -> Path:
    """Where a user may drop an engine they downloaded themselves."""
    return Path(call("engine.user_engine_dir"))


def clear_cache() -> None:
    """Forget every probe result. Used by tests and by "rescan"."""
    call("engine.clear_probe_cache")


def probe(
    path: str,
    args: list[str] | None = None,
    *,
    source: str = "path",
    timeout: float = PROBE_TIMEOUT,
) -> Candidate:
    """Run a UCI handshake against *path* and report what answered.

    Never raises. A binary that is missing, is not an engine, or hangs comes
    back as a candidate with ``ok`` false and a one-line reason — which is what
    the engine chooser shows beside a path the user typed by hand.
    """
    return _candidate(
        call(
            "engine.probe",
            {
                "path": path,
                "args": args or [],
                "source": source,
                "handshake_timeout": timeout,
                "reply_timeout": uci.REPLY_TIMEOUT,
            },
        )
    )


def find_engines(
    configured: str = "",
    configured_args: list[str] | None = None,
    *,
    probe_all: bool = True,
    timeout: float = PROBE_TIMEOUT,
) -> list[Candidate]:
    """Every usable engine on this machine, best guess first.

    *configured* is the path the user chose, and is always first in the list
    even when it does not work — an engine the user pointed at and that fails
    is a message they need to see, not an entry to drop silently.

    With *probe_all* false only *configured* is handshaked and the rest are
    reported unverified. That is the cheap answer for "is anything installed at
    all", which the menu asks on every open.
    """
    found = call(
        "engine.find_engines",
        {
            "path": configured,
            "args": configured_args or [],
            "probe_all": probe_all,
            "handshake_timeout": timeout,
            "reply_timeout": uci.REPLY_TIMEOUT,
        },
    )
    return [_candidate(data) for data in found]


def best_engine(
    configured: str = "",
    configured_args: list[str] | None = None,
    *,
    timeout: float = PROBE_TIMEOUT,
) -> Candidate | None:
    """The engine to use, or None when this machine has none."""
    found = find_engines(configured, configured_args, timeout=timeout)
    return next((candidate for candidate in found if candidate.ok), None)


def _candidate(data: dict[str, Any]) -> Candidate:
    del data["display_name"]
    return Candidate(**data)


class _ProbeCache:
    """The answers the core keeps, as far as anybody asks: how many."""

    def __len__(self) -> int:
        return call("engine.probe_cache_size")


_probe_cache = _ProbeCache()
