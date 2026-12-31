"""ChessBook Studio — chess domain core.

This package is how plugins and scripts reach the chess logic, which is compiled
from ``chessbook/rust`` into ``_native`` (see chessbook/SPEC.md §2.2). The program
uses the same Rust code without going through here.

Sub-packages
------------
core     PGN/FEN parsing, the game model, notation, NAGs, ECO.
render   FEN to diagram: SVG, chess-font text, raster fallback.
vision   Printed/digital diagram images back to FEN.
layout   Game model to book-quality XHTML.
engine   UCI engine integration (optional).

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

__version__ = "0.1.0"

#: Bumped whenever the JSON of the bridge changes shape.
BRIDGE_SCHEMA = 1

__all__ = ["BRIDGE_SCHEMA", "__version__"]
