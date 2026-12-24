"""Editing a game tree.

The move list widget lets an author restructure analysis: promote a variation
to the main line, demote the main line into a variation, delete a sub-line,
strip an annotation. Those are the operations that make the difference between
reading someone else's PGN and writing your own book.

They live here rather than in C++ for the same reason the rules do: there is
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

import chess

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


def _parent_line(game: Game, path: list[int]):
    """``(line, index)`` for the move a path addresses.

    Returns the list the move lives in, so a caller can splice it. ``None``
    when the path is not valid.
    """
    if not path:
        return None
    line = game.moves
    index = 0
    while index < len(path) - 1:
        position = path[index]
        if not 0 <= position < len(line):
            return None
        move = line[position]
        variation = path[index + 1]
        if not 0 <= variation < len(move.variations):
            return None
        line = move.variations[variation]
        index += 2
    position = path[-1]
    if not 0 <= position < len(line):
        return None
    return line, position


def promote_variation(game: Game, path: list[int]) -> EditResult:
    """Make the variation containing *path* the main line at its branch point.

    The line it replaces becomes a variation in its place, so nothing is lost:
    an author who promotes the wrong line can promote the other one back.

    The path must point inside a variation. Promoting the main line is a
    no-operation rather than an error, because a user pressing the shortcut on
    the main line means "make this primary" and it already is.
    """
    if len(path) < 3:
        return EditResult(False, game, path, "that move is already on the main line")

    # The branch point is the move that owns the variation: everything before
    # the last (move index, variation index) pair.
    branch_path = path[:-2]
    variation_index = path[-2]
    located = _parent_line(game, branch_path)
    if located is None:
        return EditResult(False, game, path, "no such move")

    line, position = located
    owner = line[position]
    if not 0 <= variation_index < len(owner.variations):
        return EditResult(False, game, path, "no such variation")

    # The tail of the current line from the branch point onwards is what the
    # variation is an alternative to.
    displaced = line[position:]
    promoted = list(owner.variations[variation_index])
    if not promoted:
        return EditResult(False, game, path, "that variation is empty")

    # Variations move with the branch, minus the one being promoted; the
    # displaced line joins them.
    others = [
        variation
        for index, variation in enumerate(owner.variations)
        if index != variation_index
    ]
    owner.variations = []

    new_head = promoted[0]
    new_head.variations = [*others, displaced]
    line[position:] = promoted

    _renumber(game)
    # ``branch_path`` already ends at the branch move's index, which is where
    # the promoted line now starts. Appending ``position`` again would address
    # a move two levels down and put the cursor somewhere the user never was.
    return EditResult(True, game, list(branch_path), "")


def demote_to_variation(game: Game, path: list[int]) -> EditResult:
    """Push the line from *path* onwards down into a variation.

    Only meaningful where there is a variation to swap with — demoting a line
    with no alternative would leave the game with a hole where its moves were.
    """
    located = _parent_line(game, path)
    if located is None:
        return EditResult(False, game, path, "no such move")

    line, position = located
    current = line[position]
    if not current.variations:
        return EditResult(
            False, game, path, "there is no variation to promote in its place"
        )

    # Symmetric with promote: the first variation takes the line's place.
    return promote_variation(game, [*path, 0, 0])


def delete_variation(game: Game, path: list[int]) -> EditResult:
    """Remove the whole variation that *path* points into."""
    if len(path) < 3:
        return EditResult(False, game, path, "that is the main line, not a variation")

    branch_path = path[:-2]
    variation_index = path[-2]
    located = _parent_line(game, branch_path)
    if located is None:
        return EditResult(False, game, path, "no such move")

    line, position = located
    owner = line[position]
    if not 0 <= variation_index < len(owner.variations):
        return EditResult(False, game, path, "no such variation")

    del owner.variations[variation_index]
    _renumber(game)
    return EditResult(True, game, list(branch_path), "")


def delete_from(game: Game, path: list[int]) -> EditResult:
    """Truncate a line at *path*, dropping that move and everything after it.

    This is how an author cuts analysis that went nowhere. The move's own
    variations go with it — they were alternatives to a move that no longer
    exists.
    """
    located = _parent_line(game, path)
    if located is None:
        return EditResult(False, game, path, "no such move")

    line, position = located
    if position == 0 and len(path) >= 3:
        # Cutting a variation at its first move removes it; an empty one would
        # print as "()".
        return delete_variation(game, path)
    del line[position:]
    _renumber(game)

    # Put the cursor on the move before the cut, which is where the line now
    # ends, or at the start if the whole line went.
    landing = [*path[:-1], position - 1] if position else path[:-2]
    return EditResult(True, game, landing, "")


def set_comment(game: Game, path: list[int], text: str, *, before: bool = False) -> EditResult:
    """Attach prose to a move. An empty string removes it."""
    move = move_at(game, path)
    if move is None:
        return EditResult(False, game, path, "no such move")
    if before:
        move.comment_before = text
    else:
        move.comment_after = text
    return EditResult(True, game, path, "")


def set_nags(game: Game, path: list[int], nags: list[int]) -> EditResult:
    """Replace a move's annotation symbols."""
    move = move_at(game, path)
    if move is None:
        return EditResult(False, game, path, "no such move")
    move.nags = sorted({int(n) for n in nags if 0 <= int(n) <= 255})
    return EditResult(True, game, path, "")


def _renumber(game: Game) -> None:
    """Restore ply numbers after a structural edit.

    A promoted variation starts at whatever ply its branch point was at, and
    everything after it shifts. Ply is what the book prints move numbers from,
    so leaving it stale would renumber the moves in the finished book.
    """
    _renumber_line(game.moves, _starting_ply(game))


def _starting_ply(game: Game) -> int:
    """Ply of the first move: 1 normally, derived from the FEN for a study."""
    if not game.start_fen:
        return 1
    try:
        return chess.Board(game.start_fen).ply() + 1
    except ValueError:
        return 1


def _renumber_line(moves: list[Move], first_ply: int) -> None:
    ply = first_ply
    for move in moves:
        move.ply = ply
        for variation in move.variations:
            # A variation replaces the move it hangs off, so it starts at the
            # same ply rather than the one after.
            _renumber_line(variation, ply)
        ply += 1
