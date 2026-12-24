"""Reading a chess diagram back out of a picture.

The target is printed and digital diagrams — book scans, PDF pages, screenshots
from websites and software. Not photographs of a physical board at an angle;
that is a different problem needing a different toolkit.

The pipeline
------------
1. Load and convert to greyscale.
2. Find the board: crop away any surrounding page, then verify the result
   divides into eight equal columns and rows.
3. Cut into sixty-four cells, trimming each cell's border so grid lines do not
   pollute the comparison.
4. Decide each square's shade from its own corners, independently of what is
   standing on it.
5. Classify every cell against every template set, and keep the set that
   explains the whole board best. That choice also identifies the source style.
6. Repair: if the position is illegal, revisit the least confident squares.

What a picture cannot tell you
------------------------------
Only the piece placement is in the image. Side to move, castling rights and en
passant are not, and :class:`FenDetection` marks them as inferred so the
interface never presents a guess as a reading. See chessbook/SPEC.md §6.3.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

import numpy as np

from sigil_chess.core.fen import fen_from_placement, infer_castling_from_placement
from sigil_chess.vision.templates import (
    CLASSES,
    TemplateSet,
    fit_cell,
    load_sets,
    normalise_cell,
    trim_cell,
)

__all__ = [
    "BoardBox",
    "FenDetection",
    "SquareReading",
    "detect_fen",
    "find_board",
    "locate_board",
    "on_white_paper",
]

#: A square below this score is flagged for review rather than trusted.
CONFIDENT = 0.75

#: How far above the empty squares' own scatter a square must stand to count as
#: occupied. Swept against the benchmark corpus rather than chosen: see
#: chessbook/tools/vision_benchmark.py.
INK_DISPERSION = 4.0

#: How well the winning template must match before a square is called a piece
#: at all — see :func:`_drop_unmatched`.
#:
#: On the degraded corpus the worst genuine piece scores 0.72 and the best
#: phantom 0.66, so this sits inside a real gap rather than on a guess. But it
#: is a narrow gap, and the benchmark shows how narrow: raising this to 0.80
#: starts deleting real pieces and takes whole-diagram accuracy at 150 dpi from
#: 87% to nothing. Move it only with a measurement.
MINIMUM_FIT = 0.70



@dataclass(frozen=True)
class BoardBox:
    """Where the board sits in the image it was found in."""

    top: int
    left: int
    height: int
    width: int

    def crop(self, grey: np.ndarray) -> np.ndarray:
        return grey[
            self.top: self.top + self.height,
            self.left: self.left + self.width,
        ]

    def inset(self, fraction: float) -> BoardBox | None:
        dy, dx = int(self.height * fraction), int(self.width * fraction)
        if self.height - 2 * dy < 32 or self.width - 2 * dx < 32:
            return None
        return BoardBox(
            self.top + dy, self.left + dx,
            self.height - 2 * dy, self.width - 2 * dx,
        )


@dataclass
class SquareReading:
    """What was read from one square.

    ``fit`` and ``confidence`` answer different questions and must not be
    conflated. ``fit`` is how closely the winning template resembled the cell,
    and it is what identifies the diagram's style — the set that explains the
    whole board best wins. ``confidence`` is how far ahead of the runner-up the
    winner was, and it is what sends a square to the reviewer: a cell two
    templates explain equally well fits both beautifully and decides nothing.
    """

    square: str
    piece: str | None
    is_light: bool
    confidence: float
    fit: float = 0.0
    runner_up: str | None = None

    @property
    def is_uncertain(self) -> bool:
        return self.confidence < CONFIDENT


@dataclass
class FenDetection:
    """The result of reading a diagram.

    ``placement`` is what the picture actually showed. Everything needed to
    make a complete FEN beyond that is guesswork, listed in ``inferred_fields``
    so the caller can mark it.
    """

    placement: str = ""
    side_to_move: str = "w"
    castling: str = "-"
    en_passant: str = "-"
    halfmove: int = 0
    fullmove: int = 1

    confidence: float = 0.0
    squares: list[SquareReading] = field(default_factory=list)
    inferred_fields: list[str] = field(default_factory=list)
    template_set: str = ""
    #: Where in the image the board was found, so a review dialog can show the
    #: reader the crop the reading was taken from. A wrong crop is obvious on
    #: sight and inexplicable from the position alone.
    board_box: tuple[int, int, int, int] | None = None
    orientation: str = "white"
    #: How the orientation was arrived at: read from the margin coordinates,
    #: guessed from the pieces, stated by the caller, or defaulted.
    orientation_source: str = "default"
    orientation_confidence: float = 0.0
    #: Likewise for side to move, which is never in the image itself.
    side_to_move_source: str = "default"
    side_to_move_evidence: str = ""
    repaired: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)

    @property
    def ok(self) -> bool:
        return bool(self.placement)

    @property
    def fen(self) -> str:
        return (
            f"{self.placement} {self.side_to_move} {self.castling} "
            f"{self.en_passant} {self.halfmove} {self.fullmove}"
        )

    @property
    def uncertain_squares(self) -> list[str]:
        return [s.square for s in self.squares if s.is_uncertain]

    def to_dict(self) -> dict[str, Any]:
        return {
            "ok": self.ok,
            "fen": self.fen,
            "placement": self.placement,
            "side_to_move": self.side_to_move,
            "castling": self.castling,
            "confidence": round(self.confidence, 4),
            "template_set": self.template_set,
            "board_box": (
                None if self.board_box is None else {
                    "top": self.board_box[0],
                    "left": self.board_box[1],
                    "height": self.board_box[2],
                    "width": self.board_box[3],
                }
            ),
            "orientation": self.orientation,
            "orientation_source": self.orientation_source,
            "orientation_confidence": round(self.orientation_confidence, 4),
            "side_to_move_source": self.side_to_move_source,
            "side_to_move_evidence": self.side_to_move_evidence,
            "inferred_fields": list(self.inferred_fields),
            "uncertain_squares": self.uncertain_squares,
            "repaired": list(self.repaired),
            "warnings": list(self.warnings),
            "squares": [
                {
                    "square": s.square,
                    "piece": s.piece,
                    "confidence": round(s.confidence, 4),
                    "runner_up": s.runner_up,
                }
                for s in self.squares
            ],
        }


# --------------------------------------------------------------------------
# Entry point
# --------------------------------------------------------------------------


def detect_fen(
    image,
    *,
    orientation: str = "auto",
    caption: str = "",
    template_sets: tuple[TemplateSet, ...] | None = None,
    repair: bool = True,
) -> FenDetection:
    """Read a diagram. Never raises; failure comes back as an empty result.

    *orientation* is ``"auto"`` to work it out from the image, or ``"white"`` or
    ``"black"`` to state it. *caption* is the text printed beside the diagram,
    if the caller has it; it is the most reliable evidence of side to move and
    the image itself carries none.
    """
    result = FenDetection(orientation="white")
    try:
        grey = _to_greyscale(image)
    except Exception as exc:  # a bad file is data, not a crash
        result.warnings.append(f"the image could not be read: {exc}")
        return result

    box, note = locate_board(grey)
    if box is None:
        result.warnings.append(note or "no chessboard was found in this image")
        return result
    if note:
        result.warnings.append(note)
    result.board_box = (box.top, box.left, box.height, box.width)

    cells = _cut(box.crop(grey))
    best = _classify_board(cells, template_sets or load_sets())
    if best is None:
        result.warnings.append("no template set matched this diagram")
        return result

    readings, template_name, score = best
    result.template_set = template_name
    result.confidence = score

    facing = _settle_orientation(result, grey, box, readings, orientation)
    result.squares = _label_squares(readings, facing)
    result.placement = _to_placement(readings, facing)

    if repair:
        _repair(result, readings, facing)

    # Only the placement was in the picture. Everything else is a guess, and
    # the caption is the only place any of it might be written down.
    _settle_side_to_move(result, caption)
    result.castling = infer_castling_from_placement(result.placement)
    result.inferred_fields = ["castling", "en_passant", "halfmove", "fullmove"]
    if result.side_to_move_source != "caption":
        result.inferred_fields.insert(0, "side_to_move")
    if result.orientation_source not in ("coordinates", "given"):
        result.inferred_fields.append("orientation")
    return result


def _settle_orientation(
    result: FenDetection,
    grey: np.ndarray,
    box: BoardBox,
    readings: list[list[SquareReading]],
    requested: str,
) -> str:
    """Record how the orientation was arrived at, and return it."""
    if requested in ("white", "black"):
        result.orientation = requested
        result.orientation_source = "given"
        result.orientation_confidence = 1.0
        return requested

    from sigil_chess.vision.orient import detect_orientation

    grid = [[readings[r][c].piece for c in range(8)] for r in range(8)]
    reading = detect_orientation(grey, box, grid)
    result.orientation = reading.value
    result.orientation_source = reading.source
    result.orientation_confidence = reading.confidence
    result.warnings.extend(reading.warnings)
    return reading.value


def _settle_side_to_move(result: FenDetection, caption: str) -> None:
    """Take side to move from the caption if it says, and mark it either way."""
    from sigil_chess.vision.caption import side_to_move_from_caption

    found = side_to_move_from_caption(caption) if caption else None
    if found is None:
        result.side_to_move = "w"
        result.side_to_move_source = "default"
        return
    result.side_to_move = found.value
    result.side_to_move_source = "caption"
    result.side_to_move_evidence = found.evidence


# --------------------------------------------------------------------------
# Finding the board
# --------------------------------------------------------------------------


def _to_greyscale(image) -> np.ndarray:
    """Accept a path, a PIL image, or an array, and return greyscale floats."""
    from PIL import Image

    if isinstance(image, np.ndarray):
        array = image.astype(float)
        return array.mean(axis=2) if array.ndim == 3 else array
    if isinstance(image, (str, bytes)) or hasattr(image, "__fspath__"):
        with Image.open(image) as opened:
            return np.asarray(on_white_paper(opened), dtype=float)
    return np.asarray(on_white_paper(image), dtype=float)


def on_white_paper(image):
    """A PIL image in greyscale, transparency showing the page behind it.

    A plain conversion drops the alpha channel, and a fully transparent pixel
    is usually stored as black: the light squares of a web diagram came out
    dark and its black pieces read as white.
    """
    from PIL import Image

    if "A" in image.getbands() or "transparency" in image.info:
        rgba = image.convert("RGBA")
        image = Image.alpha_composite(Image.new("RGBA", rgba.size, "white"), rgba)
    return image.convert("L")


def find_board(grey: np.ndarray) -> tuple[np.ndarray | None, str]:
    """Locate the board inside *grey* and return it as a square array."""
    box, note = locate_board(grey)
    return (None if box is None else box.crop(grey)), note


def locate_board(grey: np.ndarray) -> tuple[BoardBox | None, str]:
    """Where the board sits inside *grey*.

    The box rather than the crop, because what surrounds the board carries the
    rank and file labels, and those are what say which way round it is.

    The board is found by its grid, not by its outline. Every boundary between
    two files runs the full height of the board with a light square on one side
    and a dark one on the other in every rank, so it shows up as a spike in the
    column-by-column edge energy — and eight files means nine such spikes, at a
    fixed spacing. Fitting that ruler to the picture locates the board and its
    squares in one step, which matters more than it sounds: a crop that is
    right to within a few pixels is still *wrong*, because the error accumulates
    across eight columns until the last file is sampled a quarter of a square
    out and the reading comes back scrambled.

    A board cropped exactly to its own edges has no outer spikes — there is
    nothing outside it to contrast against — so the fit is scored on whatever
    of the nine it can see, and the seven inner ones are enough.

    Neither method wins everywhere, so both run and the picture decides. The
    ruler is what finds a board inside a frame, a coordinate margin or a
    side-to-move marker, all of which defeat a crop search outright. The crop
    search is the better of the two on a blurred scan, where the boundaries are
    smeared too wide for a ruler to land on. They are judged on how well the
    resulting cut lines up with the squares, which is measurable without
    classifying anything and is the only thing either of them was trying to do.
    """
    if grey.size == 0:
        return None, "the image is empty"
    if min(grey.shape) < 32:
        return None, "the image is too small to hold a diagram"

    fallback, note = _search_crops(grey)
    candidates = [box for box in (_fit_grid(grey), fallback) if box is not None]
    if not candidates:
        return None, note or "no chessboard pattern was found in this image"

    best = max(candidates, key=lambda box: _alignment(box.crop(grey)))
    return best, note if best is fallback else ""


def _alignment(board: np.ndarray) -> float:
    """How squarely a cut lines up with the squares it claims to have cut.

    Each cell's four corners are sampled separately and compared with each
    other. On a correct cut all four sit on the same square and agree; on a cut
    that is out by part of a square they straddle two squares of opposite
    shades and disagree by the full contrast of the board.

    The distinction matters because a cut can be badly wrong and still look
    like a chessboard: shift the grid a third of a square and the sixty-four
    cells still alternate light and dark, so :func:`_boardness` stays high while
    every cell contains parts of two squares and the reading is nonsense. This
    is the measurement that separates them, and it costs no classification.
    """
    height, width = board.shape
    if height < 16 or width < 16:
        return 0.0

    spreads: list[float] = []
    shades = np.zeros((8, 8))
    for row in range(8):
        for column in range(8):
            top, bottom = int(row * height / 8), int((row + 1) * height / 8)
            left, right = int(column * width / 8), int((column + 1) * width / 8)
            cell = board[top:bottom, left:right]
            if cell.size == 0:
                return 0.0
            dy, dx = max(1, cell.shape[0] // 6), max(1, cell.shape[1] // 6)
            corners = (
                float(cell[:dy, :dx].mean()), float(cell[:dy, -dx:].mean()),
                float(cell[-dy:, :dx].mean()), float(cell[-dy:, -dx:].mean()),
            )
            spreads.append(max(corners) - min(corners))
            shades[row, column] = float(np.mean(corners))

    pattern = np.indices((8, 8)).sum(axis=0) % 2
    separation = abs(shades[pattern == 0].mean() - shades[pattern == 1].mean())
    if separation < 1.0:
        return 0.0
    # The median, because a piece reaching into one corner of its own square
    # disagrees honestly and must not be mistaken for a misaligned cut.
    return float(max(0.0, 1.0 - float(np.median(spreads)) / separation))


def _fit_grid(grey: np.ndarray) -> BoardBox | None:
    """Find the nine evenly spaced lines on each axis, and read off the board.

    One spacing is fitted for both axes at once, because a chessboard's squares
    are square and that is a constraint worth spending. Fitted separately, an
    axis can settle on half the true spacing — nine lines at half pitch still
    land on four real boundaries, and with a side-to-move marker adding edges
    beside the board that was enough to win. The other axis is never fooled by
    the same thing at the same moment, so making them agree on one number
    removes the failure rather than detecting it afterwards.
    """
    region = _content_box(grey) or BoardBox(0, 0, grey.shape[0], grey.shape[1])
    patch = region.crop(grey)
    if min(patch.shape) < 32:
        return None

    height, width = patch.shape
    across = _edge_profile(patch, axis=1)
    down = _edge_profile(patch, axis=0)
    smallest = max(4.0, min(width, height) / 8.0 * 0.40)
    largest = min(width, height) / 8.0
    if largest < smallest:
        return None

    def fit(pitch: float) -> tuple[float, float, float]:
        left, score_x = _best_offset(across, width, pitch)
        top, score_y = _best_offset(down, height, pitch)
        # Each axis is scored against its own noise, so that the horizontal
        # profile — always the louder of the two, since pieces are wider than
        # they are tall — does not simply outvote the vertical one.
        total = score_x / (across.mean() or 1.0) + score_y / (down.mean() or 1.0)
        return total, left, top

    best = max(
        ((*fit(pitch), pitch) for pitch in np.arange(smallest, largest + 0.5, 0.5)),
        default=None,
    )
    if best is None:
        return None

    # Refined to a fraction of a pixel, which is not fussiness. The pitch is
    # multiplied by eight to reach the far edge, so half a pixel of error in
    # the spacing puts the last file four pixels from where it is — and it is
    # the eighth file that pays for all of it.
    best = max(
        [best, *(
            (*fit(pitch), pitch)
            for pitch in np.arange(best[3] - 0.75, best[3] + 0.75, 0.05)
            if pitch > 1.0
        )]
    )
    total, left, top, pitch = best

    # Nine lines no louder than nine arbitrary places, on both axes, is not a
    # grid. Two axes, hence twice the single-axis bar.
    if total < float(_RULER_WEIGHT.sum()) * 3.0 * 2:
        return None

    return _clamp(
        BoardBox(
            region.top + round(top),
            region.left + round(left),
            round(8 * pitch),
            round(8 * pitch),
        ),
        grey.shape,
    )


def _clamp(box: BoardBox, shape: tuple[int, ...]) -> BoardBox | None:
    """Pull a box back inside the image.

    The fit is free to place a line just outside the picture — a board printed
    flush to the edge legitimately has its boundary at minus half a pixel — and
    a negative index means something else entirely to numpy, which would slice
    from the far side and hand back a crop of the wrong part of the page.
    """
    top = max(0, box.top)
    left = max(0, box.left)
    height = min(box.height + min(0, box.top), shape[0] - top)
    width = min(box.width + min(0, box.left), shape[1] - left)
    if height < 32 or width < 32:
        return None
    return BoardBox(top, left, height, width)


def _best_offset(profile: np.ndarray, span: int, pitch: float) -> tuple[float, float]:
    """Where a ruler of this spacing fits best along *profile*, and how well."""
    limit = max(span - 8 * pitch, 0.0)
    offsets = np.arange(0.0, limit + 1.0, 0.25)
    positions = offsets[:, None] + np.arange(9)[None, :] * pitch
    # Sampled between pixels rather than at the nearest one: a boundary lies
    # between two rows, which is where the difference was measured.
    sampled = np.interp(
        positions.ravel() - 0.5,
        np.arange(profile.size, dtype=float),
        profile,
        left=0.0,
        right=0.0,
    ).reshape(positions.shape)
    scores = (sampled * _RULER_WEIGHT).sum(axis=1)
    chosen = int(np.argmax(scores))
    return float(offsets[chosen]), float(scores[chosen])


def _edge_profile(patch: np.ndarray, axis: int) -> np.ndarray:
    """How strongly each line of the given axis reads as a boundary.

    Not the sum of the change along the line, which is the obvious statistic
    and the wrong one. Every piece stands on a flat base, every base is a hard
    horizontal edge, and the bases of a whole rank line up — so summing gives
    the pieces a louder voice than the grid and the ruler fits itself to the
    furniture. The horizontal profile of a normal middlegame is dominated by
    piece bases, and the fit lands on a spacing that is not the board's.

    A low quantile asks the question that actually separates them: does this
    line change *all the way across*. A rank boundary does, because vertically
    adjacent squares are always opposite shades, in every file. A piece base
    changes one square's worth and nothing either side of it, so its quantile
    is near zero however dark it is.
    """
    difference = np.abs(np.diff(patch, axis=axis))
    profile = np.percentile(difference, 25.0, axis=1 - axis)
    # Only how far each line stands above its neighbourhood matters; a page
    # that is darker on one side must not tilt the fit.
    baseline = np.convolve(profile, np.ones(9) / 9.0, mode="same")
    return np.maximum(profile - baseline, 0.0)


#: How much each of the nine lines counts. The seven inner ones are the board
#: itself and are never in doubt: vertically adjacent squares are opposite
#: shades, so every inner boundary is a real edge in every file. The outer two
#: are whatever the designer drew around it, and a double border offers two
#: candidates a few pixels apart — enough, at full weight, to drag the whole
#: ruler outwards and shift every square with it.
_RULER_WEIGHT = np.array([0.5] + [1.0] * 7 + [0.5])


def _search_crops(grey: np.ndarray) -> tuple[BoardBox | None, str]:
    """Score whole crops and keep the most chessboard-like.

    What runs when no grid could be fitted. Cropping to the content and then
    trimming inwards, which is the obvious approach, goes wrong two ways:
    trimming a board with no frame shifts the whole grid by part of a square,
    and a font-set diagram has white light squares that a content crop eats
    into. Both are avoided by keeping the uncropped image as a candidate and
    letting the chequer pattern decide.
    """
    whole = BoardBox(0, 0, grey.shape[0], grey.shape[1])
    candidates: list[BoardBox] = [whole]
    content = _content_box(grey)
    if content is not None:
        candidates.append(content)
    for base in list(candidates):
        for inset in (0.02, 0.04, 0.06, 0.09, 0.12):
            trimmed = base.inset(inset)
            if trimmed is None:
                break
            candidates.append(trimmed)

    best, best_score = None, -1.0
    for candidate in candidates:
        score = _boardness(candidate.crop(grey))
        if score > best_score:
            best, best_score = candidate, score

    if best is None or best_score < 0.25:
        return None, "no chessboard pattern was found in this image"

    ratio = best.width / best.height if best.height else 0
    note = ""
    if not 0.9 <= ratio <= 1.1:
        note = (
            f"the detected board is {ratio:.2f} times as wide as it is tall, "
            "so the crop may be wrong"
        )
    return best, note


def _content_box(grey: np.ndarray) -> BoardBox | None:
    """The bounding box of the content, with any uniform margin dropped."""
    background = np.median(np.concatenate(
        [grey[0], grey[-1], grey[:, 0], grey[:, -1]]
    ))
    mask = np.abs(grey - background) > 12
    rows = np.flatnonzero(mask.any(axis=1))
    cols = np.flatnonzero(mask.any(axis=0))
    if rows.size == 0 or cols.size == 0:
        return None
    return BoardBox(
        int(rows[0]),
        int(cols[0]),
        int(rows[-1] - rows[0] + 1),
        int(cols[-1] - cols[0] + 1),
    )


def _boardness(grey: np.ndarray) -> float:
    """How much a crop looks like a chessboard.

    Measured on the sixty-four square centres: on a real board they split into
    two brightness groups in a strict chequer pattern, and the score is how
    cleanly they do. It ignores the pieces, since those sit in the middle of
    the square and the sample is taken from the corners.
    """
    height, width = grey.shape
    if height < 32 or width < 32:
        return 0.0

    shades = np.zeros((8, 8))
    for row in range(8):
        for column in range(8):
            top = int(row * height / 8)
            bottom = int((row + 1) * height / 8)
            left = int(column * width / 8)
            right = int((column + 1) * width / 8)
            cell = grey[top:bottom, left:right]
            if cell.size == 0:
                return 0.0
            shades[row, column] = _corner_shade(cell)

    pattern = np.indices((8, 8)).sum(axis=0) % 2
    group_a = shades[pattern == 0]
    group_b = shades[pattern == 1]
    separation = abs(group_a.mean() - group_b.mean())
    spread = group_a.std() + group_b.std() + 1e-6
    return float(separation / (separation + spread))


def _corner_shade(cell: np.ndarray) -> float:
    """The square's own colour, sampled where a piece is least likely to be.

    The mean, not the median. A chess font shades its dark squares with sparse
    diagonal hatching, so most of the pixels are white and the median of a dark
    square equals the median of a light one — which makes the chequer pattern
    invisible and the board impossible to find.
    """
    height, width = cell.shape
    dy, dx = max(1, height // 6), max(1, width // 6)
    corners = [
        cell[:dy, :dx], cell[:dy, -dx:], cell[-dy:, :dx], cell[-dy:, -dx:],
    ]
    return float(np.mean(np.concatenate([c.ravel() for c in corners])))


# --------------------------------------------------------------------------
# Cutting and classifying
# --------------------------------------------------------------------------


def _cut(board: np.ndarray) -> list[list[np.ndarray]]:
    """Split the board into sixty-four cells, row 0 at the top."""
    height, width = board.shape
    rows: list[list[np.ndarray]] = []
    for row in range(8):
        line = []
        for column in range(8):
            top = int(row * height / 8)
            bottom = int((row + 1) * height / 8)
            left = int(column * width / 8)
            right = int((column + 1) * width / 8)
            # Trimmed and resampled by the same helpers the templates use, so
            # the two can never drift apart geometrically.
            line.append(fit_cell(trim_cell(board[top:bottom, left:right])))
        rows.append(line)
    return rows


def _shade_map(cells: list[list[np.ndarray]]) -> list[list[bool]]:
    """Decide each square's shade, from the board's own chequer pattern.

    Taking each square in isolation fails on a diagram whose light squares are
    darker than another's dark ones, so the two groups are compared against
    each other and the brighter group is light.
    """
    shades = np.array([[_corner_shade(cell) for cell in row] for row in cells])
    pattern = np.indices((8, 8)).sum(axis=0) % 2
    group_a = shades[pattern == 0].mean()
    group_b = shades[pattern == 1].mean()
    light_group = 0 if group_a > group_b else 1
    return [[bool(pattern[r][c] == light_group) for c in range(8)] for r in range(8)]


def _classify_board(
    cells: list[list[np.ndarray]], sets: tuple[TemplateSet, ...]
) -> tuple[list[list[SquareReading]], str, float] | None:
    """Classify with every template set and keep the one that fits best."""
    shades = _shade_map(cells)
    normalised = [[normalise_cell(cell) for cell in row] for row in cells]

    occupied = _occupancy(cells, shades)

    best: tuple[list[list[SquareReading]], str, float] | None = None
    for template in sets:
        if not template.is_complete:
            continue
        readings = []
        total = 0.0
        for row in range(8):
            line = []
            for column in range(8):
                reading = _classify_cell(
                    normalised[row][column],
                    shades[row][column],
                    template,
                    occupied[row][column],
                )
                total += reading.fit
                line.append(reading)
            readings.append(line)
        score = total / 64
        if best is None or score > best[2]:
            best = (readings, template.identifier, score)

    if best is not None:
        _drop_unmatched(best[0])
    return best


def _drop_unmatched(readings: list[list[SquareReading]]) -> None:
    """Take back any square the winning style cannot actually explain.

    Occupancy is settled before a style is chosen, because it has to be — the
    board is its own evidence and no template is involved. That makes it blind
    to one thing: a smudge of JPEG ringing on a dark square carries as much ink
    as a piece and gets called occupied, and the classifier then dutifully names
    whichever piece it least resembles. Those are the phantom queens that
    survive every threshold, because at the point the threshold is applied there
    is nothing to compare the smudge against.

    Once a style is chosen there is. A real piece matches its own reference
    closely and a smudge matches nothing: measured on the degraded corpus, the
    worst-fitting genuine piece still scores well above the best-fitting
    phantom, with no overlap between the two. So this runs last, on the winning
    reading only, and it is a demotion and never a promotion — a square this
    pass takes back was already going to be wrong.
    """
    for row in readings:
        for reading in row:
            if reading.piece is not None and reading.fit < MINIMUM_FIT:
                reading.piece = None
                reading.runner_up = None
                # It was ink of some kind, so it goes to the reviewer rather
                # than being quietly erased.
                reading.confidence = min(reading.confidence, CONFIDENT - 0.01)


def _occupancy(
    cells: list[list[np.ndarray]], shades: list[list[bool]]
) -> tuple[list[list[bool]], list[list[np.ndarray]]]:
    """Decide which squares hold something, before deciding what.

    Emptiness cannot be settled by correlation against a template. A blank
    square is a flat field, which normalises to the zero vector and therefore
    correlates with nothing — so on a clean image empty wins only by being
    checked first, and on a noisy one it loses to whichever piece the grain
    happens to resemble. That is the failure that turns a scanned diagram into
    a board covered in imaginary pieces.

    The board answers the question about itself. Half its squares are empty and
    they are pixel-for-pixel identical, so the pixelwise median of one shade's
    squares *is* an empty square of that shade — whatever the piece style, the
    colour scheme, the scan quality, or whether the style hatches its dark
    squares. Subtract it, and what is left on an empty square is only noise.

    This replaces thresholding each square's own contrast, which fails from
    both sides at once: a chess font's hatched dark square carries more
    contrast than a white pawn outlined on a pale one, so no single threshold
    keeps the pawn without also inventing a piece on every dark square.
    """
    occupied = [[False] * 8 for _ in range(8)]

    for want_light in (True, False):
        positions = [
            (r, c) for r in range(8) for c in range(8) if shades[r][c] is want_light
        ]
        if not positions:
            continue
        stack = np.stack([cells[r][c] for r, c in positions])
        background = _empty_square(stack)
        distances = np.sqrt(np.mean((stack - background) ** 2, axis=(1, 2)))
        threshold = _ink_threshold(distances)
        for index, (row, column) in enumerate(positions):
            occupied[row][column] = bool(distances[index] > threshold)
    return occupied


def _empty_square(stack: np.ndarray) -> np.ndarray:
    """Estimate what an empty square of this shade looks like, from the board.

    A plain median over every square of the shade is right whenever most of
    them are empty, which is nearly always. The exception is the opening
    position, where exactly half are occupied and the median sits on the
    boundary. So the median is taken twice: once over everything, then again
    over only the quietest squares that first pass found.
    """
    background = np.median(stack, axis=0)
    if stack.shape[0] < 4:
        return background

    distances = np.sqrt(np.mean((stack - background) ** 2, axis=(1, 2)))
    quiet = np.argsort(distances)[: max(3, stack.shape[0] // 2)]
    return np.median(stack[quiet], axis=0)


def _ink_threshold(distances: np.ndarray) -> float:
    """Where a run of distances-from-empty divides into empty and occupied.

    Subtracting the board's own empty square leaves the empty ones at the noise
    floor, tightly clustered, and always the lowest group — so both the level
    and the width of that cluster can be measured instead of assumed, and the
    cut goes a few widths above it.

    Three terms, because any one alone breaks somewhere. The dispersion term
    carries a noisy scan, where the empty squares genuinely spread out. It
    collapses to zero on a synthetic image with no noise at all, where the
    proportional term takes over. And on a near-blank crop both go to zero
    together, which is what the absolute term is for: without it every speck of
    grain on an empty board would be promoted to a piece.
    """
    if distances.size == 0:
        return float("inf")
    quiet = np.sort(distances)[: max(2, distances.size // 2)]
    floor = float(np.median(quiet))
    dispersion = float(np.median(np.abs(quiet - floor)))
    return max(floor + INK_DISPERSION * dispersion, floor * 1.25, floor + 1.0)


def _classify_cell(
    cell: np.ndarray,
    is_light: bool,
    template: TemplateSet,
    occupied: bool,
) -> SquareReading:
    """Name the piece on an occupied square, by correlation alone.

    chessbook/SPEC.md §6.1 asks for correlation blended with silhouette overlap
    and Hu moments. Silhouette overlap was built and measured, and it makes the
    reading *worse* at every weight tried — monotonically, from 98.5% of squares
    at weight zero down to 95.5% at half. The reason it loses is the reason it
    was wanted: it throws away how dark each pixel is and keeps only where the
    ink fell, and on the degraded scans that are the hard case, where the ink
    fell is exactly what blur and JPEG ringing destroy. Correlation on the
    mean-subtracted cell already carries shape, and carries it weighted by
    confidence. Hu moments are computed from the same thresholded silhouette
    and share its failure, so they were not built.
    """
    if not occupied:
        # Occupancy is read from the board itself, so an empty square says the
        # same thing to every template set and cannot help choose between them.
        return SquareReading(
            square="", piece=None, is_light=is_light, confidence=1.0, fit=1.0
        )

    scores: list[tuple[float, str | None]] = []
    for piece in CLASSES:
        if piece is None:
            continue  # decided by ink, not by correlation
        reference = template.cell(piece, is_light)
        if reference is None:
            continue
        # Correlation of two unit vectors runs -1..1; folded to 0..1 so that a
        # fit is comparable to a margin and both mean the same thing.
        scores.append(((float((cell * reference).sum()) + 1.0) / 2.0, piece))
    if not scores:
        return SquareReading(
            square="", piece=None, is_light=is_light, confidence=0.0
        )
    scores.sort(reverse=True, key=lambda item: item[0])

    top_score, top_piece = scores[0]
    runner_up = scores[1][1] if len(scores) > 1 else None
    margin = top_score - scores[1][0] if len(scores) > 1 else top_score
    return SquareReading(
        square="",
        piece=top_piece,
        is_light=is_light,
        confidence=max(0.0, min(top_score, 0.5 + margin * 5.0)),
        fit=top_score,
        runner_up=runner_up,
    )


# --------------------------------------------------------------------------
# Assembling and repairing
# --------------------------------------------------------------------------


def _square_name(row: int, column: int, orientation: str) -> str:
    """Name the square at screen position (row, column)."""
    if orientation == "black":
        file_index = 7 - column
        rank_index = row
    else:
        file_index = column
        rank_index = 7 - row
    return f"{chr(ord('a') + file_index)}{rank_index + 1}"


def _label_squares(
    readings: list[list[SquareReading]], orientation: str
) -> list[SquareReading]:
    out = []
    for row in range(8):
        for column in range(8):
            reading = readings[row][column]
            reading.square = _square_name(row, column, orientation)
            out.append(reading)
    return out


def _to_placement(readings: list[list[SquareReading]], orientation: str) -> str:
    """Build the FEN placement field from the grid of readings."""
    grid: dict[str, str | None] = {}
    for row in range(8):
        for column in range(8):
            grid[_square_name(row, column, orientation)] = readings[row][column].piece

    ranks = []
    for rank in range(8, 0, -1):
        run = 0
        line = ""
        for file_index in range(8):
            piece = grid[f"{chr(ord('a') + file_index)}{rank}"]
            if piece is None:
                run += 1
            else:
                if run:
                    line += str(run)
                    run = 0
                line += piece
        if run:
            line += str(run)
        ranks.append(line)
    return "/".join(ranks)


def _repair(
    result: FenDetection, readings: list[list[SquareReading]], orientation: str
) -> None:
    """Fix an illegal position by revisiting the least confident squares.

    Only the readings the classifier was already unsure about are touched, and
    only when doing so makes the position legal. A confident reading is never
    overruled to satisfy a rule: a diagram really can show an illegal position,
    and silently "correcting" it would be worse than reporting it.
    """
    from sigil_chess.core.fen import validate_fen

    def is_legal(placement: str) -> bool:
        report = validate_fen(fen_from_placement(placement))
        return report.ok

    if is_legal(result.placement):
        return

    candidates = sorted(
        (readings[r][c] for r in range(8) for c in range(8)),
        key=lambda reading: reading.confidence,
    )[:8]

    for reading in candidates:
        original = reading.piece
        for replacement in (reading.runner_up, None):
            if replacement == original:
                continue
            reading.piece = replacement
            placement = _to_placement(readings, orientation)
            if is_legal(placement):
                result.placement = placement
                result.repaired.append(f"{reading.square}: {original} → {replacement}")
                result.squares = _label_squares(readings, orientation)
                return
        reading.piece = original

    result.warnings.append(
        "the position read from this diagram is not legal and could not be "
        "repaired; check the squares marked uncertain"
    )
