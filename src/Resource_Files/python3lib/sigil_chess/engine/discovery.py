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

import os
import shutil
import sys
from collections.abc import Iterator
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from sigil_chess.engine import uci

__all__ = [
    "Candidate",
    "clear_cache",
    "find_engines",
    "probe",
    "user_engine_dir",
]


#: Executables worth trying. Stockfish first because it is what the
#: documentation tells people to install; the rest are here so that somebody
#: who already runs a different engine is not told they have none.
_ENGINE_NAMES = (
    "stockfish",
    "lc0",
    "komodo",
    "berserk",
    "ethereal",
    "rubichess",
    "arasan",
)

#: How long to wait for a handshake before deciding this is not an engine.
#: A UCI engine answers in milliseconds; anything that does not answer in five
#: seconds is a file that happens to be named like one.
PROBE_TIMEOUT = 5.0

#: Keyed by (path, size, mtime, args), so replacing the binary re-probes it and
#: the same binary with different arguments is a different candidate.
_probe_cache: dict[tuple, Candidate] = {}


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
    return Path.home() / ".chessbook" / "engines"


def clear_cache() -> None:
    """Forget every probe result. Used by tests and by "rescan"."""
    _probe_cache.clear()


def _signature(path: str, args: tuple[str, ...]) -> tuple | None:
    try:
        stat = os.stat(path)
    except OSError:
        return None
    return (os.path.abspath(path), stat.st_size, int(stat.st_mtime), args)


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
    arguments = tuple(args or ())
    signature = _signature(path, arguments)
    if signature is None:
        return Candidate(path=path, args=list(arguments), source=source,
                         error="not found")

    cached = _probe_cache.get(signature)
    if cached is not None:
        # The source is where *this* lookup found it, which can differ from the
        # lookup that filled the cache; everything else is a property of the file.
        return Candidate(
            path=cached.path,
            args=list(cached.args),
            source=source,
            name=cached.name,
            author=cached.author,
            ok=cached.ok,
            error=cached.error,
            options=list(cached.options),
        )

    candidate = Candidate(path=os.path.abspath(path), args=list(arguments),
                          source=source)
    try:
        import chess.engine
    except ImportError as exc:  # pragma: no cover - python-chess is required
        candidate.error = f"python-chess unavailable: {exc}"
        return candidate

    command: str | list[str] = (
        [candidate.path, *arguments] if arguments else candidate.path
    )
    engine = None
    try:
        engine = chess.engine.SimpleEngine.popen_uci(command, timeout=timeout)
        engine.timeout = min(timeout, uci.REPLY_TIMEOUT)  # what ``quit`` waits
        identity = dict(engine.id or {})
        candidate.name = str(identity.get("name", ""))
        candidate.author = str(identity.get("author", ""))
        candidate.options = sorted(engine.options.keys())
        candidate.ok = True
    except Exception as exc:  # any failure means "not usable"
        candidate.error = f"{type(exc).__name__}: {exc}"
    finally:
        if engine is not None:
            uci.shut_down(engine)

    _probe_cache[signature] = candidate
    return candidate


def _install_locations() -> list[Path]:
    """Directories installers actually use on this platform."""
    places: list[Path] = []
    if sys.platform.startswith("win"):
        for variable in ("ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"):
            root = os.environ.get(variable)
            if not root:
                continue
            places += [
                Path(root) / "Stockfish",
                Path(root) / "stockfish",
                Path(root) / "Programs" / "stockfish",
            ]
        # Scoop and Chocolatey put shims on PATH, so they are already covered.
    elif sys.platform == "darwin":
        places += [
            Path("/opt/homebrew/bin"),
            Path("/usr/local/bin"),
            Path("/opt/local/bin"),
        ]
    else:
        places += [
            Path("/usr/games"),
            Path("/usr/local/bin"),
            Path("/usr/bin"),
            Path("/snap/bin"),
        ]
    places.append(user_engine_dir())
    return places


def _executables_in(folder: Path) -> list[Path]:
    """Files in *folder* whose name looks like one of the engines we know."""
    try:
        entries = sorted(folder.iterdir())
    except OSError:
        return []

    found: list[Path] = []
    for entry in entries:
        if not entry.is_file():
            continue
        stem = entry.stem.lower()
        # ``stockfish-17-x86-64-avx2`` is what a downloaded build is called, so
        # the test is a prefix rather than equality.
        if any(stem == name or stem.startswith(name + "-") or stem.startswith(name + "_")
               for name in _ENGINE_NAMES):
            if sys.platform.startswith("win") and entry.suffix.lower() not in (".exe", ".com"):
                continue
            found.append(entry)
    return found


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
    seen: set[str] = set()
    results: list[Candidate] = []

    def consider(path: str, source: str, *, verify: bool,
                 args: list[str] | None = None) -> None:
        absolute = os.path.abspath(path)
        key = absolute.lower() if sys.platform.startswith("win") else absolute
        if key in seen:
            return
        seen.add(key)
        if verify:
            results.append(probe(absolute, args, source=source, timeout=timeout))
        else:
            results.append(Candidate(path=absolute, args=list(args or []),
                                     source=source, ok=False,
                                     error="not probed"))

    if configured:
        consider(configured, "configured", verify=True, args=configured_args)

    for path, source in _discovered():
        consider(path, source, verify=probe_all)

    return sorted(results, key=_rank)


def _discovered() -> Iterator[tuple[str, str]]:
    """Every ``(path, source)`` that looks like an engine, ``PATH`` first."""
    for name in _ENGINE_NAMES:
        located = shutil.which(name)
        if located:
            yield located, "path"

    for folder in _install_locations():
        source = "user" if folder == user_engine_dir() else "installed"
        for entry in _executables_in(folder):
            yield str(entry), source


def _rank(candidate: Candidate) -> int:
    """Working engines first, then the configured one even if broken.

    The sort is stable, so the order within a group does not shuffle between
    runs.
    """
    configured = candidate.source == "configured"
    if candidate.ok:
        return 0 if configured else 1
    return 2 if configured else 3


def best_engine(
    configured: str = "",
    configured_args: list[str] | None = None,
    *,
    timeout: float = PROBE_TIMEOUT,
) -> Candidate | None:
    """The engine to use, or None when this machine has none."""
    for candidate in find_engines(configured, configured_args, timeout=timeout):
        if candidate.ok:
            return candidate
    return None
