"""Games to XHTML.

Phase 1's typesetter: enough to prove PGN in, book out. It already emits the
canonical ``cb-*`` markup contract from chessbook/SPEC.md §7.2 — including the
``data-fen`` and ``data-uci`` attributes that make a published book readable
back into a game model — so Phase 3's templates refine the presentation without
renegotiating the structure.

What is deliberately not here yet: the New In Chess typographic hierarchy,
variation depth styling, indexes, and chapter grouping. Those are Phase 3.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, field

from sigil_chess._core import call
from sigil_chess.core.game import Game
from sigil_chess.render.svg import RenderOptions

_CONSTANTS = call("layout.constants")

STYLESHEET = _CONSTANTS["stylesheet"]
DIAGRAM_MODES = tuple(_CONSTANTS["diagram_modes"])

__all__ = ["BookOptions", "BuildResult", "build_book", "game_to_xhtml"]


@dataclass
class BookOptions:
    """How a book is put together."""

    title: str = "Chess Games"
    author: str = ""
    language: str = "en"
    notation_language: str = "en"
    figurine: bool = False
    diagram: RenderOptions = field(default_factory=RenderOptions)
    #: Place a diagram every N plies even where the PGN asked for none. 0 = off.
    auto_diagram_every: int = 0

    diagram_mode: str = "svg"
    font_profile: str = "chessmerida"
    font_border: str = "thin"
    font_square_em: float = 1.0
    #: Subset and embed the chess font. Without it the font mode depends on the
    #: reader already having the font installed, which no reader will.
    embed_font: bool = True

    #: Board width in millimetres for the font mode, so a font diagram comes out
    #: the size the template asks for. 0 keeps ``font_square_em`` and lets the
    #: board scale with the reader's type.
    font_board_mm: float = 0.0

    #: Set figurines in a chess font rather than with the Unicode symbols.
    #:
    #: Independent of ``diagram_mode`` on purpose: a book can want Informator
    #: figurines in its prose and SVG diagrams on its boards, which is a common
    #: combination -- the figurine is a text problem and the diagram is a
    #: picture problem. The font used is ``font_profile``.
    figurine_font: bool = False

    @property
    def uses_font_diagrams(self) -> bool:
        return self.diagram_mode in ("font", "font-with-svg-fallback")

    @property
    def uses_svg_diagrams(self) -> bool:
        return self.diagram_mode in ("svg", "font-with-svg-fallback")


@dataclass
class BuildResult:
    """A finished book, plus what it cost."""

    files: dict[str, bytes]
    game_count: int
    diagram_count: int
    unique_diagrams: int
    embedded_fonts: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)

    @property
    def total_bytes(self) -> int:
        return sum(len(v) for v in self.files.values())


def build_book(games: list[Game], options: BookOptions | None = None) -> BuildResult:
    """Turn a list of games into a complete EPUB, one document per game."""
    return BuildResult(
        **call(
            "layout.build_book",
            {"games": games, "options": asdict(options or BookOptions())},
        )
    )


def game_to_xhtml(
    game: Game,
    number: int,
    options: BookOptions,
    diagram_files: dict[str, str] | None = None,
) -> tuple[str, int]:
    """Render one game as an XHTML document.

    Returns the document and how many diagrams it placed. When
    *diagram_files* is supplied, rendered SVGs are added to it keyed by href,
    and the caller is responsible for putting them in the package.
    """
    page = call(
        "layout.game_to_xhtml", {"game": game, "number": number, "options": asdict(options)}
    )
    if diagram_files is not None:
        for href, svg in page["diagrams"].items():
            diagram_files.setdefault(href, svg)
    return page["html"], page["placed"]
