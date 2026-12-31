"""Editing a game tree.

The move list widget lets an author restructure analysis: promote a variation
to the main line, demote the main line into a variation, delete a sub-line,
strip an annotation. Those are the operations that make the difference between
reading someone else's PGN and writing your own book.

They live in the core rather than in the interface for the same reason the rules do: there is
one game model, and an editing bug that corrupts a tree should be catchable by
a test rather than by a reader noticing that move 23 vanished.

Addressing
----------
A move is addressed by a **path**: a list that alternates move index and
variation index. ``[3]`` is the fourth move of the main line. ``[3, 0, 1]`` is
the second move of the first variation hanging off it. Paths are stable for the
duration of one edit and are recomputed after, because promoting a variation
renumbers everything below it — an interface that cached them would select the
wrong move on the next click.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from sigil_chess._core import call
from sigil_chess.core.game import Game, Move

__all__ = [
    "EditResult",
    "delete_from",
    "delete_variation",
    "demote_to_variation",
    "move_at",
    "promote_variation",
    "set_comment",
    "set_nags",
]


@dataclass
class EditResult:
    """What an edit did, or why it did nothing."""

    ok: bool
    game: Game
    #: Where the interface should put the cursor afterwards. Promoting a
    #: variation renumbers the tree, so the caller cannot work this out.
    path: list[int]
    message: str = ""

    def to_dict(self) -> dict:
        return {
            "ok": self.ok,
            "game": self.game.to_dict(),
            "path": list(self.path),
            "message": self.message,
        }


def move_at(game: Game, path: list[int]) -> Move | None:
    """The move a path addresses, or None if the path does not lead anywhere."""
    line = game.moves
    index = 0
    while index < len(path):
        position = path[index]
        if not 0 <= position < len(line):
            return None
        move = line[position]
        index += 1
        if index >= len(path):
            return move
        variation = path[index]
        if not 0 <= variation < len(move.variations):
            return None
        line = move.variations[variation]
        index += 1
    return None


def promote_variation(game: Game, path: list[int]) -> EditResult:
    """Make the variation containing *path* the main line at its branch point.

    The line it replaces becomes a variation in its place, so nothing is lost:
    an author who promotes the wrong line can promote the other one back.

    The path must point inside a variation. Promoting the main line is a
    no-operation rather than an error, because a user pressing the shortcut on
    the main line means "make this primary" and it already is.
    """
    return _edit(game, path, "promote")


def demote_to_variation(game: Game, path: list[int]) -> EditResult:
    """Push the line from *path* onwards down into a variation.

    Only meaningful where there is a variation to swap with — demoting a line
    with no alternative would leave the game with a hole where its moves were.
    """
    return _edit(game, path, "demote")


def delete_variation(game: Game, path: list[int]) -> EditResult:
    """Remove the whole variation that *path* points into."""
    return _edit(game, path, "delete_variation")


def delete_from(game: Game, path: list[int]) -> EditResult:
    """Truncate a line at *path*, dropping that move and everything after it.

    This is how an author cuts analysis that went nowhere. The move's own
    variations go with it — they were alternatives to a move that no longer
    exists.
    """
    return _edit(game, path, "delete_from")


def set_comment(game: Game, path: list[int], text: str, *, before: bool = False) -> EditResult:
    """Attach prose to a move. An empty string removes it."""
    return _edit(game, path, "comment", text=text, before=before)


def set_nags(game: Game, path: list[int], nags: list[int]) -> EditResult:
    """Replace a move's annotation symbols."""
    return _edit(game, path, "nags", nags=nags)


def _edit(game: Game, path: list[int], operation: str, **arguments: Any) -> EditResult:
    """Run an edit in the core, and make *game* the game it produced."""
    reply = call(
        "core.edit", {"game": game, "path": path, "operation": operation, **arguments}
    )
    if reply["ok"]:
        vars(game).update(vars(Game.from_dict(reply["game"])))
    return EditResult(reply["ok"], game, reply["path"], reply["message"])
