"""Where in the game is the caret?

The PGN tab shows a board next to the text. Put the cursor after ``24. Nxe6``
and that is the position you see. This module answers the only question that
makes that work: given the whole file and a character offset into it, which
position is the author looking at?

Three things make it more than "replay the moves":

Variations
    A caret inside ``(12. Bc4 e5)`` is looking at the variation, not the main
    line. Entering a bracket un-plays the move that was just made and the
    variation continues from there; leaving it restores what was set aside.
    Getting this wrong shows a board that is plausible and false, which is
    worse than showing nothing.

Many games in one file
    The offset selects a game before it selects a move, and each game may
    carry its own ``FEN`` header to start from.

Text that is mid-edit
    An author typing ``Nxe6`` produces ``N``, ``Nx``, ``Nxe`` on the way. None
    of those is a move. Replay stops at the first token it cannot play and
    reports it, so the board holds the last position that was real instead of
    blanking or complaining on every keystroke.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from sigil_chess._core import call
from sigil_chess.core.fen import STARTING_FEN

__all__ = ["CaretPosition", "resolve_caret"]


@dataclass(frozen=True)
class CaretPosition:
    """The board the caret is looking at."""

    #: The position, always a full FEN. Never empty: a caret before any move
    #: resolves to the game's starting position.
    fen: str = STARTING_FEN

    #: Which game in the file, counting from zero.
    game_index: int = 0

    #: Plies played to reach this position, from the game's own start.
    ply: int = 0

    #: The move that produced it, in SAN. Empty at the start of a game.
    san: str = ""

    #: True when the caret is inside a variation rather than the main line.
    in_variation: bool = False

    #: The token replay stopped on, empty when it read everything. This is the
    #: normal state while an author is typing a move, not an error to report.
    unread_token: str = ""

    def to_dict(self) -> dict[str, Any]:
        return {
            "fen": self.fen,
            "game_index": self.game_index,
            "ply": self.ply,
            "san": self.san,
            "in_variation": self.in_variation,
            "unread_token": self.unread_token,
        }


def resolve_caret(text: str, offset: int) -> CaretPosition:
    """Resolve a character offset in PGN text to a position.

    ``offset`` is clamped, so a caret past the end of the text resolves to the
    end of the last game rather than raising.
    """
    return CaretPosition(**call("core.resolve_caret", {"text": text, "offset": offset}))
