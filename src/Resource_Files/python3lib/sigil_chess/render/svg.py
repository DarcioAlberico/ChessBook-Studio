"""FEN to SVG.

The default diagram backend. SVG because it is sharp at any size, weighs a few
kilobytes, needs no embedded font, and renders in every EPUB reader tested —
which the chess-font diagrams of §5.3 cannot promise.

Constraints this module holds itself to, from chessbook/SPEC.md §5.2:

Self-contained
    No external references, no ``<image>``, no script. A reader that blocks
    remote content still shows the diagram, and an EPUB validator has nothing to
    complain about.

Under 6 KB
    Achieved by defining each piece once in ``<defs>`` and placing it with
    ``<use>``. The opening position has 32 pieces but only 12 shapes.

Byte-deterministic
    The same position and options always produce identical bytes. Books are
    diffed and rebuilt; a renderer whose output shifts between runs makes
    every rebuild look like a change.

Described, not just drawn
    ``<title>`` and ``<desc>`` carry the position in words, and
    :attr:`RenderResult.alt_text` gives the caller something real to put in an
    ``alt`` attribute. A diagram no one can read is a hole in the book.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from typing import Any

import chess

from sigil_chess._core import call

__all__ = [
    "ARROW_COLOURS",
    "RenderOptions",
    "RenderResult",
    "describe_position",
    "render_svg",
]


#: Lichess/ChessBase colour letters used in [%cal] and [%csl] markers.
ARROW_COLOURS = {
    "G": "#3f9c35",
    "R": "#c33c3c",
    "Y": "#d6a319",
    "B": "#3c6fc3",
}


@dataclass
class RenderOptions:
    """Everything that changes how a diagram looks.

    Defaults are the house style: a 45mm diagram, White at the bottom, no
    coordinates, a thin border, and a side-to-move marker — which is what a
    printed chess book sets unless it has a reason not to.
    """

    size_mm: float = 45.0
    orientation: str = "white"  # white | black
    coordinates: bool = False
    side_to_move: str = "marker"  # marker | none
    border: str = "thin"  # none | thin | double
    light: str = "#F0D9B5"
    dark: str = "#B58863"
    piece_light: str = "#FFFFFF"
    piece_dark: str = "#2B2B2B"
    outline: str = "#111111"
    border_colour: str = "#111111"
    highlights: list[str] = field(default_factory=list)
    arrows: list[str] = field(default_factory=list)
    last_move: str = ""  # a UCI move, e.g. "e2e4"
    caption: str = ""
    #: Emit both `href` and `xlink:href` on <use>. SVG 1.1 requires the second
    #: and SVG 2 the first, and EPUB readers span both generations. The cost is
    #: a few hundred bytes; the cost of getting it wrong is a blank diagram.
    compat_xlink: bool = True

    def cache_key(self, fen: str) -> str:
        """A stable identity for this position rendered with these options.

        Two calls that would produce identical bytes share a key, which is how
        a book with the same diagram in three chapters ships one file.
        """
        return call("render.svg_cache_key", {"options": asdict(self), "fen": fen})


@dataclass
class RenderResult:
    """A rendered diagram and what the caller needs to place it."""

    svg: str
    fen: str
    width_mm: float
    height_mm: float
    cache_key: str
    alt_text: str

    @property
    def byte_size(self) -> int:
        return len(self.svg.encode("utf-8"))

    def to_dict(self) -> dict[str, Any]:
        return {
            "svg": self.svg,
            "fen": self.fen,
            "width_mm": self.width_mm,
            "height_mm": self.height_mm,
            "cache_key": self.cache_key,
            "alt_text": self.alt_text,
            "byte_size": self.byte_size,
        }


def render_svg(fen: str, options: RenderOptions | None = None) -> RenderResult:
    """Render *fen* as a self-contained SVG document.

    Raises :class:`ValueError` when the FEN cannot be read at all. A FEN that
    parses but is illegal still renders — an editor has to be able to show you
    the position you are in the middle of fixing.
    """
    data = call("render.render_svg", {"fen": fen, "options": asdict(options or RenderOptions())})
    data.pop("byte_size")
    return RenderResult(**data)


def describe_position(board: chess.Board) -> str:
    """Describe a position in words, the way a book's index of positions does.

    This is what a screen reader reads out, and it is the only access a
    non-sighted reader has to the diagram.
    """
    return call("render.describe_position", {"fen": board.fen()})
