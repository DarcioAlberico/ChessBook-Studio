"""Which way round a diagram is.

A picture of a board is symmetric under a half turn, and nothing inside the
sixty-four squares breaks that symmetry: every position reachable with White at
the bottom is reachable with Black at the bottom. Getting it wrong does not
produce a wrong-looking diagram, it produces a plausible one that is a different
position, which is the worst kind of error a recogniser can make.

Two sources of evidence, in order of how much they can be trusted.

**The coordinates in the margin**, when the diagram has them. They are the only
thing in the image that actually states the answer. They are read without an OCR
engine and, more to the point, without needing to read them correctly: what is
tested is whether the eight labels down the side fit ``1..8`` upwards better
than ``8..1``, as a whole sequence. Individual glyphs may be misread and the
answer still comes out right, which is what makes template matching against a
book's unknown typeface workable at all.

**Where the pawns and the kings are**, when it does not. Pawns come from their
own side's end and most kings stay near it, and that is a tendency rather than a
rule — an endgame study can put the white king on the eighth rank. Nearly every
diagram is printed with White at the bottom, so it takes a lot for Black to be
believed there. This never speaks unless the margins were silent, and it says so
in :attr:`OrientationReading.source` so the interface can mark the reading as
inferred rather than read.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import TYPE_CHECKING

from sigil_chess._core import call
from sigil_chess.vision._pixels import array_argument

if TYPE_CHECKING:
    import numpy as np

__all__ = [
    "FILES",
    "RANKS",
    "OrientationReading",
    "detect_orientation",
    "orientation_from_pieces",
]

_CONSTANTS = call("vision.constants")

RANKS: str = _CONSTANTS["ranks"]
FILES: str = _CONSTANTS["files"]


@dataclass
class OrientationReading:
    """Which way round the board is, and on what grounds."""

    value: str = "white"  # white | black
    source: str = "default"  # coordinates | pieces | default
    confidence: float = 0.0
    warnings: list[str] = field(default_factory=list)

    @property
    def is_inferred(self) -> bool:
        """True when nothing in the image stated the orientation outright."""
        return self.source != "coordinates"

    def to_dict(self) -> dict[str, object]:
        return {
            "value": self.value,
            "source": self.source,
            "confidence": round(self.confidence, 4),
            "inferred": self.is_inferred,
            "warnings": list(self.warnings),
        }


def detect_orientation(
    grey: np.ndarray,
    box,
    grid: list[list[str | None]] | None = None,
) -> OrientationReading:
    """Decide which way round the board in *grey* at *box* is.

    *grid* is the pieces as they appear on screen, row 0 at the top, used only
    if the margins carry no coordinates. Never raises: an unreadable image
    comes back as the default with the reason attached.
    """
    return OrientationReading(
        **call(
            "vision.detect_orientation",
            {
                "image": array_argument(grey),
                "box": [box.top, box.left, box.height, box.width],
                "grid": grid,
            },
        )
    )


def orientation_from_pieces(grid: list[list[str | None]]) -> OrientationReading:
    """Guess the orientation from where each side's pawns and king are standing.

    White is taken to be at the bottom, as in nearly every diagram, unless they
    speak clearly against it. This is a tendency and not a rule — a study can
    put the white king on the eighth rank — so the result carries how lopsided
    the evidence was, and the caller is expected to show it as a guess.
    """
    return OrientationReading(**call("vision.orientation_from_pieces", {"grid": grid}))
