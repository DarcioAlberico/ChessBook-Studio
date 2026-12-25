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

from dataclasses import asdict, dataclass, field
from typing import Any

from sigil_chess._core import call
from sigil_chess.render.fontprofile import FontProfile, profile_from_dict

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
        return call("render.font_cache_key", {"options": asdict(self), "fen": fen})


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
        return call(
            "render.font_diagram_xhtml",
            {"rows": self.rows, "alt_text": self.alt_text, "css_class": css_class},
        )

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
    data = call("render.render_font_diagram", {"fen": fen, "options": asdict(opts)})
    profile = profile_from_dict(data.pop("profile"))
    return FontDiagramResult(**data, profile=profile, options=opts)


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
    return call(
        "render.css_for_profile",
        {
            "profile": profile,
            "font_href": font_href,
            "css_class": css_class,
            "square_em": square_em,
            "square_mm": square_mm,
            "border": border,
        },
    )
