"""Reading a chess diagram back out of a picture.

The target is printed and digital diagrams — book scans, PDF pages, screenshots
from websites and software. Not photographs of a physical board at an angle;
that is a different problem needing a different toolkit.

The pipeline
------------
1. Load and convert to greyscale.
2. Find the board inside the picture, wherever it divides into eight equal
   columns and rows.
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
from typing import TYPE_CHECKING, Any

from sigil_chess._core import call
from sigil_chess.vision._pixels import array_argument, image_argument

if TYPE_CHECKING:
    import numpy as np

    from sigil_chess.vision.templates import TemplateSet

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
CONFIDENT: float = call("vision.constants")["confident"]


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
        box = [self.top, self.left, self.height, self.width]
        inner = call("vision.inset", {"box": box, "fraction": fraction})
        return BoardBox(*inner) if inner else None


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
    try:
        source = image_argument(image)
    except Exception as exc:  # a bad image is data, not a crash
        return FenDetection(warnings=[f"the image could not be read: {exc}"])
    data = call(
        "vision.detect_fen",
        {
            "image": source,
            "orientation": orientation,
            "caption": caption,
            "template_sets": [_set_argument(template) for template in template_sets or ()],
            "repair": repair,
        },
    )
    data["squares"] = [SquareReading(**square) for square in data["squares"]]
    data["board_box"] = data["board_box"] and tuple(data["board_box"])
    return FenDetection(**data)


def on_white_paper(image):
    """A PIL image in greyscale, transparency showing the page behind it.

    A plain conversion drops the alpha channel, and a fully transparent pixel
    is usually stored as black: the light squares of a web diagram came out
    dark and its black pieces read as white.
    """
    from PIL import Image

    source = image_argument(image)
    if not source["on_paper"]:
        return image.convert("L")
    return Image.frombytes("L", image.size, call("vision.on_white_paper", source))


def find_board(grey: np.ndarray) -> tuple[np.ndarray | None, str]:
    """Locate the board inside *grey* and return it as a square array."""
    box, note = locate_board(grey)
    return (None if box is None else box.crop(grey)), note


def locate_board(grey: np.ndarray) -> tuple[BoardBox | None, str]:
    """Where the board sits inside *grey*.

    The box rather than the crop, because what surrounds the board carries the
    rank and file labels, and those are what say which way round it is.

    Two methods run and the picture decides which cut lines up better with the
    squares: a ruler of nine evenly spaced lines, which finds a board inside a
    frame or a coordinate margin, and a search over whole crops, which is the
    better one on a blurred scan. The second value says what is doubtful about
    the box, or why there is none.
    """
    data = call("vision.locate_board", {"image": array_argument(grey)})
    return (BoardBox(*data["box"]) if data["box"] else None), data["note"]


def _set_argument(template: TemplateSet) -> dict[str, Any]:
    """A template set of the caller's own, for a call to the core."""
    return {
        "identifier": template.identifier,
        "cells": [
            [piece, is_light, cell.astype("float64").tobytes()]
            for (piece, is_light), cell in template.cells.items()
        ],
    }
