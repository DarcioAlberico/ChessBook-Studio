"""What is actually in this book?

Four inventories, from chessbook/SPEC.md section 8.2. Between them they answer
the questions an editor asks about a manuscript that a file listing cannot:

Games
    How many, by whom, how long, how heavily diagrammed. A chapter with four
    games and eleven diagrams and one with forty games and none are both
    plausible and only one of them is what was intended.

Diagrams
    Every position, where it is used, and what it costs. Vector diagrams are
    small individually and a book has hundreds; this is where a book that is
    unexpectedly forty megabytes explains itself.

Notation
    Which symbols and NAGs the book actually uses, and which language its
    piece letters are in. A book assembled from two sources shows up here as
    two languages before a reader finds it.

Symbols and fonts
    Which chess fonts are referenced, which are embedded, and which are
    neither -- the last being a book that renders on the machine it was made
    on and nowhere else.

The markup is read with the same helpers the validator uses, so the two agree
about what a move is. See ``sigil_chess.validate``.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from collections.abc import Iterable
from dataclasses import dataclass, field
from typing import Any

from sigil_chess._core import call

__all__ = ["BookReport", "DiagramRow", "GameRow", "build_report"]


@dataclass(frozen=True)
class GameRow:
    number: int
    bookpath: str
    white: str = ""
    black: str = ""
    result: str = ""
    event: str = ""
    eco: str = ""
    moves: int = 0
    diagrams: int = 0

    def to_dict(self) -> dict[str, Any]:
        return {
            "number": self.number, "bookpath": self.bookpath,
            "white": self.white, "black": self.black, "result": self.result,
            "event": self.event, "eco": self.eco,
            "moves": self.moves, "diagrams": self.diagrams,
        }


@dataclass(frozen=True)
class DiagramRow:
    fen: str
    href: str = ""
    mode: str = "svg"
    uses: int = 0
    bytes: int = 0
    used_in: tuple[str, ...] = ()

    def to_dict(self) -> dict[str, Any]:
        return {
            "fen": self.fen, "href": self.href, "mode": self.mode,
            "uses": self.uses, "bytes": self.bytes,
            "used_in": list(self.used_in),
        }


@dataclass
class BookReport:
    games: list[GameRow] = field(default_factory=list)
    diagrams: list[DiagramRow] = field(default_factory=list)
    #: ``[{"symbol": "!?", "nag": 5, "count": 12}]``, most used first.
    notation: list[dict[str, Any]] = field(default_factory=list)
    #: ``[{"family": ..., "embedded": bool, "href": ..., "used_in": [...]}]``
    fonts: list[dict[str, Any]] = field(default_factory=list)
    #: The piece-letter languages the moves are consistent with.
    notation_languages: list[str] = field(default_factory=list)

    @property
    def total_diagram_bytes(self) -> int:
        return sum(row.bytes for row in self.diagrams)

    def to_dict(self) -> dict[str, Any]:
        return {
            "games": [g.to_dict() for g in self.games],
            "diagrams": [d.to_dict() for d in self.diagrams],
            "notation": list(self.notation),
            "fonts": list(self.fonts),
            "notation_languages": list(self.notation_languages),
            "total_diagram_bytes": self.total_diagram_bytes,
        }


def build_report(
    documents: Iterable[dict[str, str]],
    *,
    files: Iterable[dict[str, Any]] = (),
    stylesheets: Iterable[dict[str, str]] = (),
) -> BookReport:
    """Inventory a book's chess.

    ``documents`` and ``stylesheets`` are ``{"bookpath", "text"}``. ``files``
    is ``{"bookpath", "bytes"}`` for everything the book carries, which is how
    a diagram's cost is known -- the size is a property of the file, and the
    document that uses it cannot say what it is.
    """
    data = call(
        "audit.build_report",
        {"documents": documents, "files": files, "stylesheets": stylesheets},
    )
    data.pop("total_diagram_bytes")
    games = [GameRow(**row) for row in data.pop("games")]
    rows = data.pop("diagrams")
    diagrams = [DiagramRow(**{**row, "used_in": tuple(row["used_in"])}) for row in rows]
    return BookReport(games=games, diagrams=diagrams, **data)
