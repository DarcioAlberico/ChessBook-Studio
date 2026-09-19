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

#: Every template is rendered and every candidate cell resampled to this size.
CELL = 48

#: Fraction trimmed from each side of a cell before it is compared.
#:
#: The recogniser trims candidate cells to keep grid lines out of the
#: comparison, so templates must be trimmed identically. Skipping this makes
#: the piece about a seventh larger in the candidate than in the template,
#: which is enough to confuse a rook with a king.
CELL_INSET = 0.06

#: Templates are drawn at this size and then trimmed down to CELL, so the
#: trimming loses no detail.
_DRAW = int(round(CELL / (1 - 2 * CELL_INSET)))

#: The thirteen things a square can contain, in FEN letters plus empty.
CLASSES: tuple[str | None, ...] = (
    None, "P", "N", "B", "R", "Q", "K", "p", "n", "b", "r", "q", "k",
)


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
    array = np.asarray(pixels, dtype=float)
    if array.ndim == 3:
        array = array.mean(axis=2)
    height, width = array.shape
    inset_y = max(1, int(height * CELL_INSET))
    inset_x = max(1, int(width * CELL_INSET))
    if height > 4 * inset_y and width > 4 * inset_x:
        array = array[inset_y: height - inset_y, inset_x: width - inset_x]
    return array


def fit_cell(pixels: np.ndarray) -> np.ndarray:
    """Greyscale, resampled to the one size everything is compared at.

    The single place a cell changes size. Templates and candidates both come
    through here so the two cannot drift apart geometrically.
    """
    from PIL import Image

    array = np.asarray(pixels, dtype=float)
    if array.ndim == 3:
        array = array.mean(axis=2)
    if array.shape != (CELL, CELL):
        array = np.asarray(
            Image.fromarray(np.clip(array, 0, 255).astype(np.uint8)).resize(
                (CELL, CELL), Image.LANCZOS
            ),
            dtype=float,
        )
    return array


def normalise_cell(pixels: np.ndarray) -> np.ndarray:
    """Put a cell into the form templates are correlated in.

    Mean-subtracted and unit-normalised, so that correlation is invariant to
    the brightness and contrast of the source — a faded photocopy and a crisp
    PDF of the same diagram give the same numbers.
    """
    array = fit_cell(pixels)
    array = array - array.mean()
    norm = np.linalg.norm(array)
    return array / norm if norm else array


# --------------------------------------------------------------------------
# Drawing a style, once
# --------------------------------------------------------------------------


@dataclass
class _Drawing:
    """One style as it was drawn, before being softened or normalised.

    A style is rendered once and then softened to several radii, so the fonts
    are opened once rather than once per radius, and every variant of a style
    is a blur of the identical drawing.
    """

    identifier: str
    display_name: str
    source: str
    cells: dict[tuple[str | None, bool], np.ndarray] = field(default_factory=dict)


def _vector_set(light: str, dark: str, name: str) -> _Drawing:
    """Render the project's own piece set."""
    from PIL import Image, ImageDraw

    from sigil_chess.render.pieces import SQUARE_SIZE, piece_shapes

    scale = _DRAW / SQUARE_SIZE
    result = _Drawing(identifier=name, display_name=name, source="vector")

    for is_light in (True, False):
        background = light if is_light else dark
        for piece in CLASSES:
            image = Image.new("RGB", (_DRAW, _DRAW), background)
            if piece is not None:
                draw = ImageDraw.Draw(image)
                white = piece.isupper()
                fill = "#FFFFFF" if white else "#2B2B2B"
                detail = "#111111" if white else "#F2F2F2"
                for shape in piece_shapes(piece):
                    body = shape.role == "body"
                    if shape.kind == "polygon":
                        draw.polygon(
                            [(x * scale, y * scale) for x, y in shape.data],
                            fill=fill if body else detail,
                            outline="#111111" if body else None,
                        )
                    else:
                        cx, cy, rx, ry = shape.data
                        draw.ellipse(
                            [
                                (cx - rx) * scale, (cy - ry) * scale,
                                (cx + rx) * scale, (cy + ry) * scale,
                            ],
                            fill=fill if body else detail,
                            outline="#111111" if body else None,
                        )
            result.cells[(piece, is_light)] = fit_cell(trim_cell(np.asarray(image)))
    return result


# --------------------------------------------------------------------------
# Generating from a chess font
# --------------------------------------------------------------------------


def _font_set(identifier: str) -> _Drawing | None:
    """Render one chess font's squares.

    Returns ``None`` when the font is not installed on this machine — the
    profile describes an encoding, it does not contain outlines.
    """
    from PIL import Image, ImageDraw, ImageFont

    from sigil_chess.render.fontembed import find_font_file
    from sigil_chess.render.fontprofile import load_profile

    try:
        profile = load_profile(identifier)
    except Exception:  # noqa: BLE001 - a bad profile must not stop the others
        return None

    path = find_font_file(profile)
    if path is None:
        return None

    try:
        font = (
            ImageFont.truetype(str(path), _DRAW, encoding="symb")
            if profile.symbol_encoded
            else ImageFont.truetype(str(path), _DRAW)
        )
    except OSError:
        return None

    result = _Drawing(
        identifier=f"font:{identifier}",
        display_name=profile.display_name,
        source="font",
    )
    for is_light in (True, False):
        for piece in CLASSES:
            character = profile.square(piece, is_light)
            # A chess font's cell is its advance width by its full line height,
            # which is not square in every family. Drawing into a square box
            # would stretch the glyph relative to the candidate.
            image = Image.new("L", _font_cell_size(font), 255)
            ImageDraw.Draw(image).text((0, 0), character, font=font, fill=0)
            result.cells[(piece, is_light)] = fit_cell(trim_cell(np.asarray(image)))
    return result


# --------------------------------------------------------------------------
# The library
# --------------------------------------------------------------------------

#: Square colour schemes to generate vector template sets for. Diagrams in the
#: wild are overwhelmingly one of these three.
_VECTOR_SCHEMES = (
    ("vector-wood", "#F0D9B5", "#B58863"),
    ("vector-grey", "#FFFFFF", "#C0C0C0"),
    ("vector-mono", "#FFFFFF", "#808080"),
)


#: Softened copies of every set are generated at these radii.
#:
#: A scan is blurred and a template is not, and correlation between a sharp
#: reference and a soft candidate collapses — sharp templates alone score
#: around 50% on a scanned diagram, which is what you get from reading the
#: empty squares correctly and no pieces at all. Matching against softened
#: copies as well recovers them.
_BLUR_RADII = (0.0, 1.0, 2.0)


def _softened(drawing: _Drawing, radius: float) -> TemplateSet:
    """One style at one blur radius, softened on the drawing itself."""
    from PIL import Image, ImageFilter

    suffix = f"~{radius:g}" if radius else ""
    template = TemplateSet(
        identifier=f"{drawing.identifier}{suffix}",
        display_name=drawing.display_name,
        source=drawing.source,
    )
    for (piece, is_light), cell in drawing.cells.items():
        if radius:
            image = Image.fromarray(np.clip(cell, 0, 255).astype(np.uint8))
            cell = np.asarray(
                image.filter(ImageFilter.GaussianBlur(radius)), dtype=float
            )
        template.add(piece, is_light, cell)
    return template


@lru_cache(maxsize=1)
def load_sets() -> tuple[TemplateSet, ...]:
    """Every template set available on this machine, sharp and softened.

    Built once and cached: generating them costs about a second, and the result
    is the same for the life of the process.
    """
    drawings: list[_Drawing] = [
        _vector_set(light, dark, name) for name, light, dark in _VECTOR_SCHEMES
    ]

    from sigil_chess.render.fontprofile import available_profiles

    for identifier in sorted(available_profiles()):
        drawn = _font_set(identifier)
        if drawn is not None and len(drawn.cells) == len(CLASSES) * 2:
            drawings.append(drawn)

    return tuple(
        _softened(drawing, radius)
        for drawing in drawings
        for radius in _BLUR_RADII
    )


def available_sets() -> list[str]:
    return [template.identifier for template in load_sets()]


def _font_cell_size(font) -> tuple[int, int]:
    """A chess font's cell is its advance width by its full line height."""
    ascent, descent = font.getmetrics()
    return max(1, round(font.getlength("p"))), ascent + descent
