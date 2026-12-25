"""Reading side to move out of the words printed beside a diagram.

chessbook/SPEC.md §6.3 is blunt about it: an image carries the piece placement
and nothing else. Side to move is not a property of the picture, and no amount
of looking at the picture harder will produce it.

It is, however, almost always written down — under the diagram, in the running
text, or in a marker in the margin. A book that shows a position without saying
whose move it is has failed its reader, so the caption is not a fallback here,
it is the primary source. When a diagram is being read back out of an EPUB the
caption arrives as text from the markup rather than as pixels, which is why this
module parses strings and does no image work at all.

What it will not do is guess. A caption that does not say returns ``None``, and
the caller records side to move as defaulted rather than read. Presenting ``w``
as though it had been found in the book is the failure this whole module exists
to avoid.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass

from sigil_chess._core import call

__all__ = ["CaptionReading", "side_to_move_from_caption"]


@dataclass(frozen=True)
class CaptionReading:
    """Side to move, and the words it was read from."""

    value: str  # "w" or "b"
    evidence: str


def side_to_move_from_caption(caption: str) -> CaptionReading | None:
    """Find who is to move in *caption*, or ``None`` if it does not say.

    Returns ``None`` rather than a default on purpose. Every caller has to
    decide what to do with a caption that is silent, and handing them ``w``
    takes that decision away and hides that it was ever made.
    """
    found = call("vision.side_to_move_from_caption", {"caption": caption or ""})
    return CaptionReading(**found) if found else None
