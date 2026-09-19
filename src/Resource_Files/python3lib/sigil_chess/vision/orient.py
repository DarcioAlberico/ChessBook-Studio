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

**Where the pieces are**, when it does not. White's men are usually nearer
White's end of the board, and that is a tendency rather than a rule — an endgame
study can put every white piece on the eighth rank. This never speaks unless
the margins were silent, and it says so in :attr:`OrientationReading.source` so
the interface can mark the reading as inferred rather than read.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from functools import lru_cache

import numpy as np

__all__ = [
    "FILES",
    "OrientationReading",
    "RANKS",
    "detect_orientation",
    "orientation_from_pieces",
]

#: Every label is normalised to this many pixels square before comparison.
GLYPH = 28

RANKS = "12345678"
FILES = "abcdefgh"

#: Below this, the margin is treated as carrying no legible coordinates. A
#: label matched this poorly is a smudge, a page number, or a caption.
LEGIBLE = 0.30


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
    try:
        reading = _from_coordinates(grey, box)
    except Exception as exc:  # noqa: BLE001 - a bad crop is data, not a crash
        reading = None
        grid_note = f"the margins could not be read: {exc}"
    else:
        grid_note = ""

    if reading is not None:
        return reading

    if grid is not None:
        from_pieces = orientation_from_pieces(grid)
        if grid_note:
            from_pieces.warnings.append(grid_note)
        return from_pieces

    return OrientationReading(
        value="white",
        source="default",
        confidence=0.0,
        warnings=[grid_note] if grid_note else
        ["this diagram carries no coordinates, so White at the bottom was assumed"],
    )


# --------------------------------------------------------------------------
# Reading the margin
# --------------------------------------------------------------------------


def _from_coordinates(grey: np.ndarray, box) -> OrientationReading | None:
    """Read the rank and file labels around the board, if there are any."""
    votes: list[tuple[str, float, str]] = []

    for strip, along, alphabet, forward, name in _margins(grey, box):
        if strip is None:
            continue
        glyphs = _split(strip, along)
        vote = _sequence_vote(glyphs, alphabet, forward)
        if vote is not None:
            votes.append((*vote, name))

    if not votes:
        return None

    weight = {"white": 0.0, "black": 0.0}
    for value, strength, _ in votes:
        weight[value] += strength

    winner = "white" if weight["white"] >= weight["black"] else "black"
    total = weight["white"] + weight["black"]
    margin = abs(weight["white"] - weight["black"]) / total if total else 0.0

    warnings: list[str] = []
    disagreeing = {value for value, _, _ in votes}
    if len(disagreeing) > 1:
        warnings.append(
            "the rank and file labels disagree about which way round this "
            "diagram is; check it before using the position"
        )
    return OrientationReading(
        value=winner,
        source="coordinates",
        confidence=float(min(1.0, margin)),
        warnings=warnings,
    )


def _margins(grey: np.ndarray, box):
    """The four strips around the board, each with how to slice it.

    Rank labels run down a side and file labels across an end, and a book may
    put them on either side of the board. All four are offered; the ones that
    hold no legible sequence drop out by themselves.
    """
    height, width = grey.shape
    bottom = box.top + box.height
    right = box.left + box.width

    yield (
        _strip(grey, 0, box.top, box.left, box.height, vertical=True),
        "vertical", RANKS, False, "ranks left",
    )
    yield (
        _strip(grey, right, box.top, width - right, box.height, vertical=True),
        "vertical", RANKS, False, "ranks right",
    )
    yield (
        _strip(grey, box.left, bottom, box.width, height - bottom, vertical=False),
        "horizontal", FILES, True, "files below",
    )
    yield (
        _strip(grey, box.left, 0, box.width, box.top, vertical=False),
        "horizontal", FILES, True, "files above",
    )


def _strip(
    grey: np.ndarray, left: int, top: int, width: int, height: int, *, vertical: bool
) -> np.ndarray | None:
    """A margin, cropped to whatever ink it holds."""
    thickness = width if vertical else height
    if thickness < 6 or (height if vertical else width) < 32:
        return None
    strip = grey[top: top + height, left: left + width]
    if strip.size == 0:
        return None

    axis = 0 if vertical else 1
    background = float(np.percentile(strip, 90))
    inked = strip < background - 25
    coverage = inked.mean(axis=axis)

    # A line inked along nearly its whole length is the board's own frame,
    # which sits inside this margin and is not a label. Left in, it is picked
    # up as ink in every one of the eight bands, so each label gets cropped to
    # a box the height of the whole band with a frame line down the side of it,
    # and nothing matches anything. The labels themselves never come close:
    # eight of them cover an eighth of the strip each at most.
    keep = coverage > 0
    keep &= coverage < 0.6
    marked = np.flatnonzero(keep)
    if marked.size == 0:
        return None

    # Trimmed to the label column so a wide page margin does not shrink the
    # labels to nothing when they are normalised.
    if vertical:
        return strip[:, marked[0]: marked[-1] + 1]
    return strip[marked[0]: marked[-1] + 1, :]


def _split(strip: np.ndarray, along: str) -> list[np.ndarray | None]:
    """Cut a margin into the eight bands that line up with the board's squares."""
    span = strip.shape[0] if along == "vertical" else strip.shape[1]
    bands = []
    for index in range(8):
        start = int(index * span / 8)
        stop = int((index + 1) * span / 8)
        band = strip[start:stop, :] if along == "vertical" else strip[:, start:stop]
        bands.append(_normalise_glyph(band))
    return bands


def _normalise_glyph(band: np.ndarray) -> np.ndarray | None:
    """Isolate the mark in a band and put it in comparable form.

    Cropped to its own ink and padded back to a square, so that a ``1`` and an
    ``8`` are compared as shapes at the same scale rather than as one narrow
    and one wide patch of a fixed box.
    """
    from PIL import Image

    if band.size == 0:
        return None
    background = float(np.percentile(band, 90))
    mask = band < background - 25
    if int(mask.sum()) < 4:
        return None

    rows = np.flatnonzero(mask.any(axis=1))
    cols = np.flatnonzero(mask.any(axis=0))
    crop = band[rows[0]: rows[-1] + 1, cols[0]: cols[-1] + 1]
    if min(crop.shape) < 2:
        return None

    side = max(crop.shape)
    square = np.full((side, side), background, dtype=float)
    top = (side - crop.shape[0]) // 2
    left = (side - crop.shape[1]) // 2
    square[top: top + crop.shape[0], left: left + crop.shape[1]] = crop

    resized = np.asarray(
        Image.fromarray(np.clip(square, 0, 255).astype(np.uint8)).resize(
            (GLYPH, GLYPH), Image.LANCZOS
        ),
        dtype=float,
    )
    centred = resized - resized.mean()
    norm = float(np.linalg.norm(centred))
    return centred / norm if norm else None


def _sequence_vote(
    glyphs: list[np.ndarray | None], alphabet: str, forward: bool
) -> tuple[str, float] | None:
    """Which reading of the eight labels fits better, and by how much.

    The two hypotheses are scored as whole sequences and compared. Scoring the
    sequence rather than each label is what makes this survive a typeface the
    templates do not contain: half the glyphs can be misread and the surviving
    half still settles the direction, because the wrong hypothesis has to
    explain *eight* labels in the wrong order.
    """
    templates = _glyph_templates()
    ascending = list(alphabet) if forward else list(reversed(alphabet))
    descending = list(reversed(ascending))

    best = {"white": 0.0, "black": 0.0}
    seen = 0
    for index, glyph in enumerate(glyphs):
        if glyph is None:
            continue
        seen += 1
        best["white"] += _match(glyph, templates.get(ascending[index], ()))
        best["black"] += _match(glyph, templates.get(descending[index], ()))

    if seen < 4:
        return None  # too few labels to call a sequence a sequence
    white, black = best["white"] / seen, best["black"] / seen
    if max(white, black) < LEGIBLE:
        return None

    value = "white" if white >= black else "black"
    return value, abs(white - black)


def _match(glyph: np.ndarray, references: tuple[np.ndarray, ...]) -> float:
    """The best correlation between a label and one character's renderings."""
    if not references:
        return 0.0
    return max(float((glyph * reference).sum()) for reference in references)


# --------------------------------------------------------------------------
# The reference glyphs
# --------------------------------------------------------------------------


@lru_cache(maxsize=1)
def _glyph_templates() -> dict[str, tuple[np.ndarray, ...]]:
    """Every coordinate character, rendered in whatever faces are installed.

    A book's coordinates are set in whatever the book is set in, which is not
    knowable in advance. Several faces are tried and a label is scored against
    its best, so a serif book is not read through a sans reference.
    """
    from PIL import Image, ImageDraw

    templates: dict[str, list[np.ndarray]] = {}
    for font in _text_fonts():
        for character in RANKS + FILES:
            image = Image.new("L", (GLYPH * 3, GLYPH * 3), 255)
            ImageDraw.Draw(image).text(
                (GLYPH, GLYPH // 2), character, font=font, fill=0
            )
            prepared = _normalise_glyph(np.asarray(image, dtype=float))
            if prepared is not None:
                templates.setdefault(character, []).append(prepared)
    return {key: tuple(value) for key, value in templates.items()}


#: Faces to render the reference coordinates in. Not an exhaustive list and
#: does not need to be: the sequence test tolerates a book set in none of them.
_TEXT_FACES = (
    "arial.ttf", "times.ttf", "georgia.ttf", "calibri.ttf", "cour.ttf",
    "DejaVuSans.ttf", "DejaVuSerif.ttf",
    "LiberationSans-Regular.ttf", "LiberationSerif-Regular.ttf",
    "Helvetica.ttc", "Times.ttc", "Georgia.ttf",
)


def _text_fonts() -> list:
    """Load the reference faces that this machine actually has."""
    import os
    from pathlib import Path

    from PIL import ImageFont

    from sigil_chess.render.fontembed import FONT_DIRS

    found = []
    for directory in FONT_DIRS:
        base = Path(os.path.expandvars(os.path.expanduser(directory)))
        if not base.is_dir():
            continue
        for name in _TEXT_FACES:
            candidate = base / name
            if not candidate.is_file():
                continue
            try:
                found.append(ImageFont.truetype(str(candidate), GLYPH * 2))
            except OSError:
                continue

    if not found:
        # Pillow's built-in bitmap face. Coarse, but the sequence test only
        # needs the eight labels ranked against each other.
        found.append(ImageFont.load_default(size=GLYPH * 2))
    return found


# --------------------------------------------------------------------------
# Falling back on the pieces
# --------------------------------------------------------------------------


def orientation_from_pieces(grid: list[list[str | None]]) -> OrientationReading:
    """Guess the orientation from where each side's men are standing.

    White's army is usually nearer White's end. This is a tendency and not a
    rule — a study can put every white piece on the eighth rank — so the result
    carries how lopsided the evidence was, and the caller is expected to show
    it as a guess.
    """
    white_rows = [
        row for row in range(len(grid))
        for piece in grid[row] if piece and piece.isupper()
    ]
    black_rows = [
        row for row in range(len(grid))
        for piece in grid[row] if piece and piece.islower()
    ]

    if not white_rows or not black_rows:
        return OrientationReading(
            value="white",
            source="default",
            confidence=0.0,
            warnings=[
                "only one side has pieces on this board, so which way round it "
                "is cannot be guessed; White at the bottom was assumed"
            ],
        )

    separation = float(np.mean(white_rows) - np.mean(black_rows))
    value = "white" if separation >= 0 else "black"
    # Seven rows apart is as lopsided as a board can be; scale against that.
    confidence = min(1.0, abs(separation) / 7.0)
    return OrientationReading(
        value=value,
        source="pieces",
        confidence=confidence,
        warnings=[
            "this diagram carries no coordinates, so which way round it is was "
            "guessed from where the pieces stand"
        ],
    )
