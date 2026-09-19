"""FEN to a diagram set in a chess font.

The other backend. Where :mod:`sigil_chess.render.svg` draws a picture, this one
writes *text* — eight lines of eight characters, styled with a font whose glyphs
happen to be chess squares. It is how printed chess books have been typeset for
forty years, and it has real advantages over an image:

* it reflows and scales with the reader's own type size;
* it costs a couple of hundred bytes instead of a couple of kilobytes;
* it is selectable, searchable text.

And one real risk: a reader that ignores ``@font-face`` shows the raw
characters, which is gibberish. That is why the markup produced here carries an
SVG alongside and the stylesheet swaps them, and why SVG remains the default.
See chessbook/SPEC.md §5.6.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import hashlib
from dataclasses import dataclass, field
from typing import Any

import chess

from sigil_chess.core.fen import parse_fen
from sigil_chess.render.fontprofile import FontProfile, load_profile
from sigil_chess.render.svg import describe_position

__all__ = [
    "FontDiagramOptions",
    "FontDiagramResult",
    "css_for_profile",
    "render_font_diagram",
]

DEFAULT_CSS_CLASS = "cb-font-board"


@dataclass
class FontDiagramOptions:
    """How a font diagram is laid out."""

    profile: str = "chessmerida"
    orientation: str = "white"  # white | black
    border: str = "thin"  # a style name from the profile, or "none"
    #: Board width as a proportion of the reader's text size. Chess fonts are
    #: monospaced, so eight squares wide is eight ems at 1em per square.
    square_em: float = 1.0
    caption: str = ""

    def cache_key(self, fen: str) -> str:
        payload = "|".join(
            [fen, self.profile, self.orientation, self.border, f"{self.square_em:g}"]
        )
        return hashlib.sha1(payload.encode("utf-8")).hexdigest()[:16]


@dataclass
class FontDiagramResult:
    """A rendered font diagram."""

    rows: list[str]
    fen: str
    profile: FontProfile
    cache_key: str
    alt_text: str
    options: FontDiagramOptions = field(default_factory=FontDiagramOptions)

    @property
    def text(self) -> str:
        return "\n".join(self.rows)

    @property
    def font_family(self) -> str:
        return self.profile.family

    def to_xhtml(self, *, css_class: str = DEFAULT_CSS_CLASS) -> str:
        """The diagram as XHTML.

        Each rank is its own element rather than one block with line breaks,
        so a stylesheet can control the leading exactly. Squares must touch;
        a single stray pixel of line spacing draws a white grid across the
        board.
        """
        lines = "".join(
            f'<span class="cb-rank">{_escape(row)}</span>' for row in self.rows
        )
        return f'<div class="{css_class}" role="img" aria-label="{_escape(self.alt_text)}">{lines}</div>'

    def to_dict(self) -> dict[str, Any]:
        return {
            "rows": list(self.rows),
            "text": self.text,
            "fen": self.fen,
            "profile": self.profile.identifier,
            "font_family": self.font_family,
            "cache_key": self.cache_key,
            "alt_text": self.alt_text,
            "characters": sorted(set("".join(self.rows))),
        }


def render_font_diagram(
    fen: str, options: FontDiagramOptions | None = None
) -> FontDiagramResult:
    """Render *fen* as rows of chess-font characters."""
    opts = options or FontDiagramOptions()
    report = parse_fen(fen)
    if report.normalized is None:
        detail = "; ".join(i.message for i in report.errors) or "unreadable FEN"
        raise ValueError(detail)

    profile = load_profile(opts.profile)
    board = chess.Board(report.normalized, chess960=report.chess960)
    flipped = opts.orientation == "black"

    body: list[str] = []
    for row in range(8):
        rank = row if flipped else 7 - row
        line = []
        for column in range(8):
            file = 7 - column if flipped else column
            square = chess.square(file, rank)
            piece = board.piece_at(square)
            # a1 is dark, and (file + rank) is even exactly on the dark squares.
            is_light = (file + rank) % 2 == 1
            line.append(profile.square(piece.symbol() if piece else None, is_light))
        body.append("".join(line))

    rows = _frame(body, profile, opts.border)
    mover = "White" if board.turn == chess.WHITE else "Black"
    caption = opts.caption or f"Chess diagram, {mover} to move"

    return FontDiagramResult(
        rows=rows,
        fen=report.normalized,
        profile=profile,
        cache_key=opts.cache_key(report.normalized),
        alt_text=f"{caption}. {describe_position(board)}",
        options=opts,
    )


def _frame(body: list[str], profile: FontProfile, style: str) -> list[str]:
    """Wrap the eight board rows in the font's frame characters."""
    frame = profile.border_style(style)
    if not frame:
        return body
    top = frame["top_left"] + frame["top"] * 8 + frame["top_right"]
    bottom = frame["bottom_left"] + frame["bottom"] * 8 + frame["bottom_right"]
    return [top, *(frame["left"] + row + frame["right"] for row in body), bottom]


def css_for_profile(
    profile: FontProfile,
    *,
    font_href: str = "",
    css_class: str = DEFAULT_CSS_CLASS,
    square_em: float = 1.0,
    square_mm: float = 0.0,
    border: str = "",
) -> str:
    """The stylesheet a font diagram needs.

    Three things matter and all three are easy to get wrong:

    ``line-height`` must equal the square height exactly, or white bands appear
    between the ranks. ``white-space: pre`` stops a reader collapsing the runs
    of spaces that are the light squares. And the font must not be allowed to
    fall back — a substituted font renders the board as literal letters, so the
    stack ends at the chess family and the fallback is handled by swapping in
    the SVG instead.

    *square_mm* is the board width the book wants, which is how a font diagram
    comes out the same size as the SVG of the same position rather than at
    whatever the reader's text size happens to be. Absolute units are the right
    tool here for once: the width has to agree with a picture measured in
    millimetres.

    How many characters span that width depends on *border*: ten with a frame
    (eight squares between two frame columns) and eight without. Dividing by
    ten always made an unframed board come out a fifth too small — and in a
    hybrid book the same diagram was 36 mm for a reader who loaded the font
    and 45 mm for one who fell back to the SVG.

    Falling back to ``square_em`` when no width is given keeps the diagram
    scaling with the reader's type, which is what a book without a fixed
    diagram size should do.
    """
    face = ""
    if font_href:
        face = (
            "@font-face {\n"
            f'  font-family: "{profile.family}";\n'
            f'  src: url("{font_href}");\n'
            "  font-weight: normal;\n"
            "  font-style: normal;\n"
            "}\n\n"
        )

    columns = 10 if profile.border_style(border) else 8
    size = (
        f"{square_mm / columns:g}mm" if square_mm > 0 else f"{square_em:g}em"
    )

    return (
        f"{face}"
        f".{css_class} {{\n"
        f'  font-family: "{profile.family}";\n'
        f"  font-size: {size};\n"
        f"  line-height: {profile.line_height:g};\n"
        f"  letter-spacing: {profile.letter_spacing:g}em;\n"
        "  white-space: pre;\n"
        "  text-align: center;\n"
        "  margin: 0.9em auto;\n"
        "  font-variant-ligatures: none;\n"
        "}\n"
        f".{css_class} .cb-rank {{\n"
        "  display: block;\n"
        f"  line-height: {profile.line_height:g};\n"
        "}\n"
    )


def _escape(text: str) -> str:
    return (
        text.replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace('"', "&quot;")
    )
