"""Opening classification.

An index of openings is what makes a games collection usable as reference
rather than read front to back, and it needs every game to carry an ECO code.
Most PGN in the wild does not: the tag is missing, or wrong, or was written by
software that classified by move order and got transpositions wrong.

So codes are derived from the *position*, not from the move sequence. Each entry
below is stored under the position it reaches, and a game is classified by
replaying it and keeping the deepest entry any position matched. A Sicilian
Najdorf reached through a Scheveningen move order classifies as a Najdorf,
which is what a reader looking it up expects.

Scope and provenance
--------------------
All **500 ECO codes**, A00 to E99, one entry each: the shortest line the source
gives for a code, which is the position where that code begins. A game that
goes deeper than any entry gets the last code it passed through; a game whose
opening is outside the table gets none.

The table is **generated**, not written, by ``chessbook/tools/build_eco_table.py``
from `lichess-org/chess-openings <https://github.com/lichess-org/chess-openings>`_,
a curated and machine-validated data set released under CC0 — public domain, so
compatible with this project's GPLv3.

That choice matters more than it looks. The test suite replays every line, so a
wrong *move sequence* fails loudly. But a wrong *code* attached to a legal
sequence fails silently and misclassifies every book built with it, and recalled
ECO codes are exactly the kind of thing that looks right and is not. Generating
from an authoritative set removes the class of error the tests cannot see.

Regenerate rather than edit: hand-fixing one line here is how the table drifts
away from the source it claims to come from.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass

import chess

from sigil_chess._core import call
from sigil_chess.core.game import Game

#: One ``(code, name, moves)`` per ECO code, moves in English SAN from the
#: initial position. The table itself is in the core: ``eco_table.rs``.
ECO_LINES: tuple[tuple[str, str, str], ...] = tuple(map(tuple, call("core.eco_lines")))

__all__ = [
    "ECO_LINES",
    "EcoResult",
    "classify_game",
    "classify_moves",
    "eco_letter_name",
    "lookup_position",
]


@dataclass(frozen=True)
class EcoResult:
    """What a game was classified as."""

    code: str = ""
    name: str = ""
    ply: int = 0
    #: True when the code came from the game's own PGN tag rather than the
    #: position. The interface marks derived codes so an editor can tell.
    from_header: bool = False

    @property
    def is_known(self) -> bool:
        return bool(self.code)

    def to_dict(self) -> dict:
        return {
            "code": self.code,
            "name": self.name,
            "ply": self.ply,
            "from_header": self.from_header,
        }


def lookup_position(board: chess.Board) -> EcoResult:
    """Classify a single position, if it is in the table."""
    return EcoResult(**call("core.lookup_position", {"fen": board.fen()}))


def classify_moves(moves: list[str] | tuple[str, ...]) -> EcoResult:
    """Classify a sequence of English SAN moves.

    Replays the line and keeps the deepest entry any position matched, so a
    Najdorf reached through a Scheveningen move order still classifies as a
    Najdorf. Illegal or unreadable moves stop the walk rather than raising —
    a game that goes wrong at move 30 still gets its opening classified.

    The replay stops once no table entry could still match; see
    :data:`TRANSPOSITION_MARGIN`.
    """
    return EcoResult(**call("core.classify_moves", {"moves": moves}))


def classify_game(game: Game, *, prefer_header: bool = True) -> EcoResult:
    """Classify a game, preferring its own ECO tag when it has one.

    ``prefer_header=False`` forces derivation, which is how a book gets
    consistent codes across a PGN whose tags came from several sources.

    A game that starts from a set-up position is never classified: an endgame
    study has no opening, and guessing one would be worse than leaving it out.
    """
    return EcoResult(
        **call("core.classify_game", {"game": game, "prefer_header": prefer_header})
    )


def eco_letter_name(letter: str) -> str:
    """The volume name for an ECO letter, for index headings."""
    return call("core.eco_letter_name", {"text": letter})
