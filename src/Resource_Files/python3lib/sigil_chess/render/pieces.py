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


def _polygon(*points: tuple[float, float], role: str = BODY) -> Shape:
    return Shape("polygon", tuple(points), role)


def _ellipse(cx: float, cy: float, rx: float, ry: float | None = None,
             *, role: str = BODY) -> Shape:
    return Shape("ellipse", (cx, cy, rx, ry if ry is not None else rx), role)


#: The plinth every piece stands on, so they share a baseline.
_BASE = _polygon((10.5, 30.0), (34.5, 30.0), (36.5, 36.0), (8.5, 36.0))

_PAWN = [
    _ellipse(22.5, 13.5, 5.6),
    _polygon((17.8, 18.4), (27.2, 18.4), (29.5, 30.0), (15.5, 30.0)),
    _polygon((12.5, 30.0), (32.5, 30.0), (34.5, 36.0), (10.5, 36.0)),
]

_ROOK = [
    # Crenellated top: four merlons with three gaps between them.
    _polygon(
        (11.0, 7.5), (16.0, 7.5), (16.0, 11.5), (19.8, 11.5),
        (19.8, 7.5), (25.2, 7.5), (25.2, 11.5), (29.0, 11.5),
        (29.0, 7.5), (34.0, 7.5), (34.0, 15.5), (11.0, 15.5),
    ),
    _polygon((14.0, 15.5), (31.0, 15.5), (29.5, 30.0), (15.5, 30.0)),
    _BASE,
]

_BISHOP = [
    _ellipse(22.5, 6.2, 2.4),
    _ellipse(22.5, 16.0, 7.2, 9.0),
    # The mitre slit, which is what tells a bishop from a pawn at small sizes.
    _polygon((21.4, 9.5), (26.6, 15.0), (25.2, 16.2), (20.0, 10.7), role=DETAIL),
    _polygon((15.0, 23.0), (30.0, 23.0), (31.2, 26.4), (13.8, 26.4)),
    _polygon((15.6, 26.4), (29.4, 26.4), (31.0, 30.0), (14.0, 30.0)),
    _BASE,
]

_QUEEN = [
    # Five points, each capped with a bead.
    _ellipse(9.0, 10.0, 2.2),
    _ellipse(16.0, 7.2, 2.2),
    _ellipse(22.5, 5.8, 2.5),
    _ellipse(29.0, 7.2, 2.2),
    _ellipse(36.0, 10.0, 2.2),
    _polygon(
        (11.0, 21.5), (9.0, 10.0), (14.6, 16.6), (16.0, 7.2),
        (22.5, 14.6), (29.0, 7.2), (30.4, 16.6), (36.0, 10.0), (34.0, 21.5),
    ),
    _polygon((11.6, 21.5), (33.4, 21.5), (31.2, 30.0), (13.8, 30.0)),
    _BASE,
]

_KING = [
    # The cross, drawn as one outline so it strokes cleanly.
    _polygon(
        (20.9, 3.5), (24.1, 3.5), (24.1, 7.0), (27.6, 7.0),
        (27.6, 10.2), (24.1, 10.2), (24.1, 14.2), (20.9, 14.2),
        (20.9, 10.2), (17.4, 10.2), (17.4, 7.0), (20.9, 7.0),
    ),
    _polygon(
        (15.0, 18.0), (18.2, 14.2), (26.8, 14.2), (30.0, 18.0),
        (31.6, 30.0), (13.4, 30.0),
    ),
    _BASE,
]

_KNIGHT = [
    # A horse's head facing left. The three features that make it read as a
    # knight rather than a wedge: the muzzle juts out to the left, the throat
    # cuts back in beneath it, and the ear points up off the poll.
    _polygon(
        (13.5, 30.0),   # front of the neck, at the base
        (14.6, 24.0),   # chest
        (17.6, 21.0),   # throat, set back
        (13.0, 19.4),   # jaw, jutting forward again
        (9.8, 16.8),    # nose, the leftmost point
        (11.6, 13.4),   # top of the muzzle
        (16.0, 12.0),   # bridge of the nose
        (19.6, 9.0),    # forehead
        (21.6, 5.0),    # front of the ear
        (24.0, 3.2),    # ear tip
        (25.6, 8.6),    # poll, behind the ear
        (29.0, 11.0),   # top of the mane
        (31.6, 16.0),   # mane
        (32.6, 23.0),   # back of the neck
        (32.6, 30.0),
    ),
    _ellipse(17.8, 15.0, 1.5, role=DETAIL),
    _BASE,
]

_SHAPES: dict[str, list[Shape]] = {
    "P": _PAWN,
    "R": _ROOK,
    "B": _BISHOP,
    "Q": _QUEEN,
    "K": _KING,
    "N": _KNIGHT,
}


def piece_shapes(piece: str) -> list[Shape]:
    """Return the display list for a piece letter.

    Accepts either case; colour is the caller's business, since both sides use
    the same outlines and differ only in fill.
    """
    key = piece.upper()
    if key not in _SHAPES:
        raise KeyError(f"unknown piece {piece!r}")
    return list(_SHAPES[key])
