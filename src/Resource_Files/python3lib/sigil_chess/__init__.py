"""ChessBook Studio — chess domain core.

This package holds every piece of chess logic in the application. The C++ layer
owns presentation and integration only; it reaches this package through
``ChessRoutines`` (see chessbook/SPEC.md §2.2). Keeping the domain here means it
stays testable with plain pytest, without a Qt build.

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

#: Bumped whenever the JSON exchanged with the C++ layer changes shape.
#: ChessRoutines refuses to talk to a core with an unexpected value.
BRIDGE_SCHEMA = 1

__all__ = ["BRIDGE_SCHEMA", "__version__"]
