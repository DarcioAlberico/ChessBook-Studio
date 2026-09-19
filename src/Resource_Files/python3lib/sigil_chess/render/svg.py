"""FEN to SVG.

The default diagram backend. SVG because it is sharp at any size, weighs a few
kilobytes, needs no embedded font, and renders in every EPUB reader tested —
which the chess-font diagrams of §5.3 cannot promise.

Constraints this module holds itself to, from chessbook/SPEC.md §5.2:

Self-contained
    No external references, no ``<image>``, no script. A reader that blocks
    remote content still shows the diagram, and an EPUB validator has nothing to
    complain about.

Under 6 KB
    Achieved by defining each piece once in ``<defs>`` and placing it with
    ``<use>``. The opening position has 32 pieces but only 12 shapes.

Byte-deterministic
    The same position and options always produce identical bytes. Books are
    diffed and rebuilt; a renderer whose output shifts between runs makes
    every rebuild look like a change.

Described, not just drawn
    ``<title>`` and ``<desc>`` carry the position in words, and
    :attr:`RenderResult.alt_text` gives the caller something real to put in an
    ``alt`` attribute. A diagram no one can read is a hole in the book.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import hashlib
import json
from dataclasses import asdict, dataclass, field
from typing import Any

import chess

from sigil_chess.core.fen import parse_fen
from sigil_chess.render.pieces import SQUARE_SIZE, Shape, piece_shapes

__all__ = [
    "ARROW_COLOURS",
    "RenderOptions",
    "RenderResult",
    "describe_position",
    "render_svg",
]

BOARD_SIZE = SQUARE_SIZE * 8  # 360 units

#: Lichess/ChessBase colour letters used in [%cal] and [%csl] markers.
ARROW_COLOURS = {
    "G": "#3f9c35",
    "R": "#c33c3c",
    "Y": "#d6a319",
    "B": "#3c6fc3",
}
_DEFAULT_MARK_COLOUR = ARROW_COLOURS["Y"]

_COORD_MARGIN = 16.0
_MARKER_MARGIN = 15.0
_BORDER_WIDTH = {"none": 0.0, "thin": 2.0, "double": 5.0}

_PIECE_NAMES = {
    "K": "King",
    "Q": "Queen",
    "R": "Rook",
    "B": "Bishop",
    "N": "Knight",
    "P": "Pawn",
}


@dataclass
class RenderOptions:
    """Everything that changes how a diagram looks.

    Defaults are the house style: a 45mm diagram, White at the bottom, no
    coordinates, a thin border, and a side-to-move marker — which is what a
    printed chess book sets unless it has a reason not to.
    """

    size_mm: float = 45.0
    orientation: str = "white"  # white | black
    coordinates: bool = False
    side_to_move: str = "marker"  # marker | none
    border: str = "thin"  # none | thin | double
    light: str = "#F0D9B5"
    dark: str = "#B58863"
    piece_light: str = "#FFFFFF"
    piece_dark: str = "#2B2B2B"
    outline: str = "#111111"
    border_colour: str = "#111111"
    highlights: list[str] = field(default_factory=list)
    arrows: list[str] = field(default_factory=list)
    last_move: str = ""  # a UCI move, e.g. "e2e4"
    caption: str = ""
    #: Emit both `href` and `xlink:href` on <use>. SVG 1.1 requires the second
    #: and SVG 2 the first, and EPUB readers span both generations. The cost is
    #: a few hundred bytes; the cost of getting it wrong is a blank diagram.
    compat_xlink: bool = True

    def cache_key(self, fen: str) -> str:
        """A stable identity for this position rendered with these options.

        Two calls that would produce identical bytes share a key, which is how
        a book with the same diagram in three chapters ships one file.
        """
        payload = json.dumps(
            {"fen": fen, **asdict(self)}, sort_keys=True, ensure_ascii=False
        )
        return hashlib.sha1(payload.encode("utf-8")).hexdigest()[:16]


@dataclass
class RenderResult:
    """A rendered diagram and what the caller needs to place it."""

    svg: str
    fen: str
    width_mm: float
    height_mm: float
    cache_key: str
    alt_text: str

    @property
    def byte_size(self) -> int:
        return len(self.svg.encode("utf-8"))

    def to_dict(self) -> dict[str, Any]:
        return {
            "svg": self.svg,
            "fen": self.fen,
            "width_mm": self.width_mm,
            "height_mm": self.height_mm,
            "cache_key": self.cache_key,
            "alt_text": self.alt_text,
            "byte_size": self.byte_size,
        }


def render_svg(fen: str, options: RenderOptions | None = None) -> RenderResult:
    """Render *fen* as a self-contained SVG document.

    Raises :class:`ValueError` when the FEN cannot be read at all. A FEN that
    parses but is illegal still renders — an editor has to be able to show you
    the position you are in the middle of fixing.
    """
    opts = options or RenderOptions()
    report = parse_fen(fen)
    if report.normalized is None:
        detail = "; ".join(i.message for i in report.errors) or "unreadable FEN"
        raise ValueError(detail)

    board = chess.Board(report.normalized, chess960=report.chess960)
    flipped = opts.orientation == "black"

    layout = _Layout(opts)
    out: list[str] = []

    xlink_ns = ' xmlns:xlink="http://www.w3.org/1999/xlink"' if opts.compat_xlink else ""
    out.append(
        f'<svg xmlns="http://www.w3.org/2000/svg"{xlink_ns} version="1.1" '
        f'viewBox="0 0 {_num(layout.width)} {_num(layout.height)}" '
        f'width="{_num(opts.size_mm)}mm" height="{_num(layout.height_mm(opts))}mm" '
        # Stroke properties inherit, so declaring them once here saves repeating
        # them on every piece group.
        f'stroke-width="1.2" stroke-linejoin="round" '
        f'role="img" aria-label="{_esc(_short_description(board, opts))}">'
    )
    out.append(f"<title>{_esc(_short_description(board, opts))}</title>")
    out.append(f"<desc>{_esc(describe_position(board))}</desc>")

    out.extend(_defs(board, opts))
    out.extend(_board_squares(layout, opts))
    out.extend(_marks(layout, opts, flipped))
    out.extend(_border(layout, opts))
    out.extend(_pieces(board, layout, flipped, compat=opts.compat_xlink))
    out.extend(_arrows(layout, opts, flipped))
    out.extend(_coordinates(layout, opts, flipped))
    out.extend(_side_marker(board, layout, opts))

    out.append("</svg>")
    svg = "".join(out)

    return RenderResult(
        svg=svg,
        fen=report.normalized,
        width_mm=opts.size_mm,
        height_mm=layout.height_mm(opts),
        cache_key=opts.cache_key(report.normalized),
        alt_text=_short_description(board, opts) + ". " + describe_position(board),
    )


# --------------------------------------------------------------------------
# Layout
# --------------------------------------------------------------------------


class _Layout:
    """Where the board sits inside the viewBox, once padding is accounted for."""

    def __init__(self, opts: RenderOptions) -> None:
        self.border = _BORDER_WIDTH.get(opts.border, _BORDER_WIDTH["thin"])
        pad_left = _COORD_MARGIN if opts.coordinates else 0.0
        pad_bottom = _COORD_MARGIN if opts.coordinates else 0.0
        pad_right = _MARKER_MARGIN if opts.side_to_move == "marker" else 0.0

        self.origin_x = pad_left + self.border
        self.origin_y = self.border
        self.width = pad_left + BOARD_SIZE + 2 * self.border + pad_right
        self.height = BOARD_SIZE + 2 * self.border + pad_bottom

    def height_mm(self, opts: RenderOptions) -> float:
        return round(opts.size_mm * self.height / self.width, 3)

    def square_xy(self, file: int, rank: int, flipped: bool) -> tuple[float, float]:
        """Top-left corner of the square at *file*/*rank* (both 0-7, a1 = 0,0)."""
        column = 7 - file if flipped else file
        row = rank if flipped else 7 - rank
        return (
            self.origin_x + column * SQUARE_SIZE,
            self.origin_y + row * SQUARE_SIZE,
        )


# --------------------------------------------------------------------------
# Fragments
# --------------------------------------------------------------------------


def _defs(board: chess.Board, opts: RenderOptions) -> list[str]:
    """Define each piece present in the position exactly once."""
    needed: list[tuple[str, bool]] = []
    for square in chess.SQUARES:
        piece = board.piece_at(square)
        if piece is None:
            continue
        key = (piece.symbol().upper(), piece.color == chess.WHITE)
        if key not in needed:
            needed.append(key)
    if not needed:
        return []

    # Sorted so the output does not depend on which squares happened to be
    # scanned first: identical positions must produce identical bytes.
    needed.sort(key=lambda item: (item[0], not item[1]))

    out = ["<defs>"]
    for letter, is_white in needed:
        fill = opts.piece_light if is_white else opts.piece_dark
        detail = opts.outline if is_white else opts.piece_light
        # Fill and stroke go on the group, not on each primitive. Repeating
        # them per shape costs about 3 KB on a full board -- half the budget.
        out.append(
            f'<g id="{_piece_id(letter, is_white)}" fill="{fill}" stroke="{opts.outline}">'
        )
        for shape in piece_shapes(letter):
            out.append(_shape_svg(shape, detail))
        out.append("</g>")
    out.append("</defs>")
    return out


def _shape_svg(shape: Shape, detail: str) -> str:
    """Emit one primitive, inheriting colour from its group unless it is detail."""
    style = "" if shape.role == "body" else f' fill="{detail}" stroke="none"'

    if shape.kind == "polygon":
        points = " ".join(f"{_num(x)},{_num(y)}" for x, y in shape.data)
        return f'<polygon points="{points}"{style}/>'

    cx, cy, rx, ry = shape.data
    if rx == ry:
        return f'<circle cx="{_num(cx)}" cy="{_num(cy)}" r="{_num(rx)}"{style}/>'
    return (
        f'<ellipse cx="{_num(cx)}" cy="{_num(cy)}" '
        f'rx="{_num(rx)}" ry="{_num(ry)}"{style}/>'
    )


def _board_squares(layout: _Layout, opts: RenderOptions) -> list[str]:
    """Draw the board as two rectangles' worth of ink, not sixty-four.

    The light squares are one filled backdrop; only the dark squares are drawn
    individually. That halves the square markup for free.
    """
    out = [
        f'<rect x="{_num(layout.origin_x)}" y="{_num(layout.origin_y)}" '
        f'width="{_num(BOARD_SIZE)}" height="{_num(BOARD_SIZE)}" fill="{opts.light}"/>'
    ]
    parts: list[str] = []
    for rank in range(8):
        for file in range(8):
            if (file + rank) % 2 == 1:
                continue  # light square, already covered by the backdrop
            x, y = layout.square_xy(file, rank, flipped=False)
            parts.append(
                f"M{_num(x)} {_num(y)}h{_num(SQUARE_SIZE)}v{_num(SQUARE_SIZE)}h-{_num(SQUARE_SIZE)}z"
            )
    out.append(f'<path d="{"".join(parts)}" fill="{opts.dark}"/>')
    return out


def _marks(layout: _Layout, opts: RenderOptions, flipped: bool) -> list[str]:
    """Square highlights and the last-move trail, drawn under the pieces."""
    out: list[str] = []

    for token in _last_move_squares(opts.last_move):
        out.append(_square_overlay(token, _DEFAULT_MARK_COLOUR, 0.4, layout, flipped))

    for token in opts.highlights:
        colour, square = _split_colour(token)
        out.append(_square_overlay(square, colour, 0.45, layout, flipped))

    return [fragment for fragment in out if fragment]


def _square_overlay(
    square_name: str, colour: str, opacity: float, layout: _Layout, flipped: bool
) -> str:
    try:
        square = chess.parse_square(square_name)
    except ValueError:
        return ""
    x, y = layout.square_xy(
        chess.square_file(square), chess.square_rank(square), flipped
    )
    return (
        f'<rect x="{_num(x)}" y="{_num(y)}" width="{_num(SQUARE_SIZE)}" '
        f'height="{_num(SQUARE_SIZE)}" fill="{colour}" opacity="{_num(opacity)}"/>'
    )


def _border(layout: _Layout, opts: RenderOptions) -> list[str]:
    if layout.border <= 0:
        return []
    half = layout.border / 2
    out = [
        f'<rect x="{_num(layout.origin_x - half)}" y="{_num(layout.origin_y - half)}" '
        f'width="{_num(BOARD_SIZE + layout.border)}" '
        f'height="{_num(BOARD_SIZE + layout.border)}" fill="none" '
        f'stroke="{opts.border_colour}" stroke-width="{_num(layout.border)}"/>'
    ]
    if opts.border == "double":
        inset = layout.border * 1.6
        out.append(
            f'<rect x="{_num(layout.origin_x + inset)}" y="{_num(layout.origin_y + inset)}" '
            f'width="{_num(BOARD_SIZE - 2 * inset)}" height="{_num(BOARD_SIZE - 2 * inset)}" '
            f'fill="none" stroke="{opts.border_colour}" stroke-width="0.8"/>'
        )
    return out


def _pieces(
    board: chess.Board, layout: _Layout, flipped: bool, *, compat: bool
) -> list[str]:
    """Place every piece with a <use>, in a fixed square order."""
    out: list[str] = []
    for square in chess.SQUARES:
        piece = board.piece_at(square)
        if piece is None:
            continue
        x, y = layout.square_xy(
            chess.square_file(square), chess.square_rank(square), flipped
        )
        ref = _piece_id(piece.symbol().upper(), piece.color == chess.WHITE)
        link = f'href="#{ref}"'
        if compat:
            link += f' xlink:href="#{ref}"'
        out.append(f'<use {link} x="{_num(x)}" y="{_num(y)}"/>')
    return out


def _arrows(layout: _Layout, opts: RenderOptions, flipped: bool) -> list[str]:
    """Draw [%cal]-style arrows between square centres."""
    out: list[str] = []
    for index, token in enumerate(opts.arrows):
        colour, body = _split_colour(token)
        if len(body) != 4:
            continue
        try:
            start = chess.parse_square(body[:2])
            end = chess.parse_square(body[2:])
        except ValueError:
            continue

        x1, y1 = _centre(layout, start, flipped)
        x2, y2 = _centre(layout, end, flipped)
        head = f"ah{index}"
        out.append(
            f'<marker id="{head}" markerWidth="4" markerHeight="4" refX="2.6" refY="2" '
            f'orient="auto"><path d="M0 0L4 2L0 4z" fill="{colour}"/></marker>'
        )
        out.append(
            f'<line x1="{_num(x1)}" y1="{_num(y1)}" x2="{_num(x2)}" y2="{_num(y2)}" '
            f'stroke="{colour}" stroke-width="5" stroke-linecap="round" '
            f'opacity="0.75" marker-end="url(#{head})"/>'
        )
    return out


def _coordinates(layout: _Layout, opts: RenderOptions, flipped: bool) -> list[str]:
    if not opts.coordinates:
        return []
    size = 11.0
    colour = opts.border_colour
    out: list[str] = []

    for rank in range(8):
        label = str(rank + 1)
        _, y = layout.square_xy(0, rank, flipped)
        out.append(
            f'<text x="{_num(layout.origin_x - 5)}" y="{_num(y + SQUARE_SIZE / 2 + 4)}" '
            f'font-size="{_num(size)}" fill="{colour}" text-anchor="end" '
            f'font-family="serif">{label}</text>'
        )

    for file in range(8):
        label = chr(ord("a") + file)
        x, _ = layout.square_xy(file, 0, flipped)
        out.append(
            f'<text x="{_num(x + SQUARE_SIZE / 2)}" '
            f'y="{_num(layout.origin_y + BOARD_SIZE + layout.border + 12)}" '
            f'font-size="{_num(size)}" fill="{colour}" text-anchor="middle" '
            f'font-family="serif">{label}</text>'
        )
    return out


def _side_marker(
    board: chess.Board, layout: _Layout, opts: RenderOptions
) -> list[str]:
    """The small square that tells the reader whose move it is.

    Filled means Black to move, hollow means White — the convention printed
    chess books have used for decades. It sits at the bottom right, outside the
    board, where it does not compete with the position.
    """
    if opts.side_to_move != "marker":
        return []
    black_to_move = board.turn == chess.BLACK
    size = 8.0
    x = layout.origin_x + BOARD_SIZE + layout.border + 2
    y = layout.origin_y + BOARD_SIZE - size
    fill = opts.outline if black_to_move else "none"
    return [
        f'<rect x="{_num(x)}" y="{_num(y)}" width="{_num(size)}" height="{_num(size)}" '
        f'fill="{fill}" stroke="{opts.outline}" stroke-width="1.2"/>'
    ]


# --------------------------------------------------------------------------
# Description
# --------------------------------------------------------------------------


def describe_position(board: chess.Board) -> str:
    """Describe a position in words, the way a book's index of positions does.

    This is what a screen reader reads out, and it is the only access a
    non-sighted reader has to the diagram.
    """
    parts: list[str] = []
    for colour, name in ((chess.WHITE, "White"), (chess.BLACK, "Black")):
        listed: list[str] = []
        for piece_type in (chess.KING, chess.QUEEN, chess.ROOK, chess.BISHOP,
                           chess.KNIGHT, chess.PAWN):
            squares = sorted(board.pieces(piece_type, colour))
            if not squares:
                continue
            letter = chess.piece_symbol(piece_type).upper()
            prefix = "" if piece_type == chess.PAWN else letter
            listed.append(
                ", ".join(f"{prefix}{chess.square_name(s)}" for s in squares)
            )
        parts.append(f"{name}: {'; '.join(listed) if listed else 'no pieces'}")
    return ". ".join(parts) + "."


def _short_description(board: chess.Board, opts: RenderOptions) -> str:
    if opts.caption:
        return opts.caption
    mover = "White" if board.turn == chess.WHITE else "Black"
    return f"Chess diagram, {mover} to move"


# --------------------------------------------------------------------------
# Helpers
# --------------------------------------------------------------------------


def _piece_id(letter: str, is_white: bool) -> str:
    return f"{'w' if is_white else 'b'}{letter.lower()}"


def _centre(layout: _Layout, square: int, flipped: bool) -> tuple[float, float]:
    x, y = layout.square_xy(
        chess.square_file(square), chess.square_rank(square), flipped
    )
    return x + SQUARE_SIZE / 2, y + SQUARE_SIZE / 2


def _split_colour(token: str) -> tuple[str, str]:
    """Split a ``[%cal]``/``[%csl]`` token into its colour and its squares.

    ``"Ge2e4"`` gives green and ``e2e4``; a bare ``"e2e4"`` gets the default.
    """
    if token and token[0] in ARROW_COLOURS:
        return ARROW_COLOURS[token[0]], token[1:]
    return _DEFAULT_MARK_COLOUR, token


def _last_move_squares(uci: str) -> list[str]:
    if len(uci) < 4:
        return []
    return [uci[:2], uci[2:4]]


def _num(value: float) -> str:
    """Format a number compactly and identically on every run."""
    rounded = round(float(value), 2)
    if rounded == int(rounded):
        return str(int(rounded))
    return f"{rounded:.2f}".rstrip("0").rstrip(".")


def _esc(text: str) -> str:
    return (
        text.replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace('"', "&quot;")
    )
