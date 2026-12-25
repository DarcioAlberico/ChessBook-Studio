"""The reference glyphs the recogniser matches against.

Templates are *generated*, never collected. Every diagram this project can
produce — the vector piece set, and every chess font with a validated profile —
is rendered into a normalised cell, and those renderings become the library. Two
consequences worth stating:

* the recogniser is exact on diagrams this project produced, which is the common
  case when reworking a book;
* adding support for a new source is adding a profile, not gathering a dataset.

A template set is one visual style: twenty-six cells, being thirteen square
contents (empty plus six pieces of each colour) on each of the two square
shades. Recognition tries every set and keeps the one that explains the board
best, which is also how the source style gets identified.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from functools import lru_cache
from typing import TYPE_CHECKING, Any

from sigil_chess._core import call
from sigil_chess.vision._pixels import array_argument

if TYPE_CHECKING:
    import numpy as np

__all__ = [
    "CELL",
    "CELL_INSET",
    "CLASSES",
    "TemplateSet",
    "available_sets",
    "fit_cell",
    "load_sets",
    "normalise_cell",
    "trim_cell",
]

_CONSTANTS: dict[str, Any] = call("vision.constants")

#: Every template is rendered and every candidate cell resampled to this size.
CELL: int = _CONSTANTS["cell"]

#: Fraction trimmed from each side of a cell before it is compared, templates
#: and candidates alike, to keep grid lines out of the comparison.
CELL_INSET: float = _CONSTANTS["cell_inset"]

#: The thirteen things a square can contain, in FEN letters plus empty.
CLASSES: tuple[str | None, ...] = tuple(_CONSTANTS["classes"])


@dataclass
class TemplateSet:
    """One visual style's reference cells."""

    identifier: str
    display_name: str
    source: str  # "vector" or "font"
    #: {(piece or None, is_light): normalised cell}
    cells: dict[tuple[str | None, bool], np.ndarray] = field(default_factory=dict)

    @property
    def is_complete(self) -> bool:
        return len(self.cells) == len(CLASSES) * 2

    def cell(self, piece: str | None, is_light: bool) -> np.ndarray | None:
        return self.cells.get((piece, is_light))

    def add(self, piece: str | None, is_light: bool, drawn: np.ndarray) -> None:
        """Record one reference cell. The single place a template is stored."""
        self.cells[(piece, is_light)] = normalise_cell(drawn)


def trim_cell(pixels: np.ndarray) -> np.ndarray:
    """Cut the rim off a cell, the one way both templates and candidates do it."""
    return _cell("trim_cell", pixels)


def fit_cell(pixels: np.ndarray) -> np.ndarray:
    """Greyscale, resampled to the one size everything is compared at.

    The single place a cell changes size. Templates and candidates both come
    through here so the two cannot drift apart geometrically.
    """
    return _cell("fit_cell", pixels)


def normalise_cell(pixels: np.ndarray) -> np.ndarray:
    """Put a cell into the form templates are correlated in.

    Mean-subtracted and unit-normalised, so that correlation is invariant to
    the brightness and contrast of the source — a faded photocopy and a crisp
    PDF of the same diagram give the same numbers.
    """
    return _cell("normalise_cell", pixels)


@lru_cache(maxsize=1)
def load_sets() -> tuple[TemplateSet, ...]:
    """Every template set available on this machine, sharp and softened.

    A copy for looking at: the recogniser reads the core's own.
    """
    import numpy as np

    return tuple(
        TemplateSet(
            identifier=data["identifier"],
            display_name=data["display_name"],
            source=data["source"],
            cells={
                (piece, is_light): np.frombuffer(cell).reshape(CELL, CELL).copy()
                for piece, is_light, cell in data["cells"]
            },
        )
        for data in call("vision.load_sets")
    )


def available_sets() -> list[str]:
    return call("vision.available_sets")


def _cell(operation: str, pixels: Any) -> np.ndarray:
    import numpy as np

    image = array_argument(np.asarray(pixels, dtype=float))
    data = call(f"vision.{operation}", {"image": image})
    return np.frombuffer(data["pixels"]).reshape(data["shape"]).copy()
