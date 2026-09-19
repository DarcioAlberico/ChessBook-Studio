"""Turning positions into diagrams.

Three backends share one contract, so a book can switch how its diagrams are
made without any other change:

``svg``
    The default. Vector, self-contained, a few kilobytes, renders everywhere.
``fontdiag``
    Diagrams as text set in a chess font. Reflowable and faithful to print
    tradition, but only where the reader honours @font-face. (Phase 2.)
``raster``
    PNG, for legacy readers and for print output. (Phase 2.)

See chessbook/SPEC.md §5.
"""

from sigil_chess.render.pieces import PIECE_KEYS, SQUARE_SIZE, Shape, piece_shapes
from sigil_chess.render.svg import (
    ARROW_COLOURS,
    RenderOptions,
    RenderResult,
    describe_position,
    render_svg,
)

__all__ = [
    "ARROW_COLOURS",
    "PIECE_KEYS",
    "SQUARE_SIZE",
    "RenderOptions",
    "RenderResult",
    "Shape",
    "describe_position",
    "piece_shapes",
    "render_svg",
]
