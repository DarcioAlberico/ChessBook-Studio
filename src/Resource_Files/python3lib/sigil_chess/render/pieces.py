"""The vector piece set.

Original artwork, authored for this project and licensed with it under the
GPLv3. Nothing here is traced from, converted out of, or derived from any
existing chess font or piece set — which matters, because most of the good ones
(TTFritz, the Chess Informant faces) are proprietary and cannot be redistributed
at all. See chessbook/SPEC.md §5.4.

Pieces are described as a display list of geometric primitives rather than SVG
path strings. Two reasons:

* the same description drives the SVG backend and the raster fallback, so the
  two can never drift apart;
* primitives are inspectable and adjustable, where a path string is write-only.

The trade is that everything is polygons and ellipses, giving a flat,
geometric set. That is a deliberate style, and it reads cleanly at the 45mm a
printed diagram actually occupies. A more elaborate set is a design task, not an
engineering one, and is queued for polish.

Coordinates live on a 45x45 grid with y running down, matching the square size
used by the board renderer. Everything stays inside a 6-unit margin so pieces on
adjacent squares never touch.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass

from sigil_chess._core import call

__all__ = ["PIECE_KEYS", "SQUARE_SIZE", "Shape", "piece_shapes"]


#: The grid every shape below is drawn on.
SQUARE_SIZE = 45.0


#: Piece letters, in the order a book lists them.
PIECE_KEYS = ("K", "Q", "R", "B", "N", "P")


BODY = "body"


DETAIL = "detail"


@dataclass(frozen=True)
class Shape:
    """One primitive in a piece's display list.

    ``kind`` is ``"polygon"`` or ``"ellipse"``. Polygons carry a tuple of
    ``(x, y)`` points; ellipses carry ``(cx, cy, rx, ry)``.

    ``role`` decides colour. ``body`` takes the piece's fill with the outline
    stroked around it. ``detail`` — the knight's eye, the bishop's mitre slit —
    must *contrast* with the fill rather than match the outline, or it vanishes
    on a black piece. Backends resolve it against the piece colour, not the
    stroke colour.
    """

    kind: str
    data: tuple
    role: str = BODY


def piece_shapes(piece: str) -> list[Shape]:
    """Return the display list for a piece letter.

    Accepts either case; colour is the caller's business, since both sides use
    the same outlines and differ only in fill.
    """
    return [
        Shape(
            shape["kind"],
            tuple(tuple(item) if isinstance(item, list) else item for item in shape["data"]),
            shape["role"],
        )
        for shape in call("render.piece_shapes", {"piece": piece})
    ]
