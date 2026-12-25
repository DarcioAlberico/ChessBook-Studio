"""Setting a game the way a chess book does.

The Phase 1 renderer in :mod:`sigil_chess.layout.basic` proved the path and
fixed the markup contract. This one does the typography: the conventions a
reader of published chess books reads without noticing, and misses immediately
when they are absent.

What those conventions actually are
-----------------------------------
**Move numbers appear where they are needed and nowhere else.** White's move
takes ``12.``; Black's takes nothing at all — unless something interrupted the
line, in which case it takes ``12…`` so the reader is not lost. Printing
``12…`` after every white move is the commonest tell of a generated book.

**Variations nest with alternating delimiters.** A first-level variation is in
parentheses, a second in brackets, a third in parentheses again. Three levels of
parentheses is unreadable.

**Assessment symbols belong to the move before them.** ``⩲`` must never begin a
line, so it is joined to the preceding move with a word joiner.

**The header block never splits from its first move**, and a diagram never
splits across a page.

See chessbook/MARKUP.md for the class names, which are frozen.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import re
from dataclasses import asdict, dataclass, field

from sigil_chess._core import call
from sigil_chess.core.game import Game

__all__ = ["TypesetOptions", "TypesetResult", "typeset_game"]


@dataclass
class TypesetOptions:
    """Typographic choices for one book."""

    notation_language: str = "en"
    figurine: bool = True
    #: Draw the figurine with a chess font instead of the Unicode symbol.
    #:
    #: Empty means Unicode (``♘f3``), which is what most modern books set and
    #: what every reader can render. Naming a family switches to the
    #: Informator look: the move still *reads* ``Nf3`` in the text layer and a
    #: re-addressed font draws the N as a knight. See
    #: :func:`sigil_chess.render.fontembed.figurine_font` for why the letter
    #: stays rather than the glyph being substituted.
    figurine_font_family: str = ""
    castling: str = "O-O"
    #: Depth beyond which variations are folded away entirely. 0 means keep all.
    max_variation_depth: int = 0
    #: Print the game number in the header block.
    show_game_number: bool = True
    nag_style: str = "unicode"

    #: Run comments and variations into the paragraph they belong to, the way
    #: the PGN reads, instead of giving each its own block.
    #:
    #: The default splits: a comment interrupts, a variation interrupts, and an
    #: annotated game becomes a column of short paragraphs. Run in, the move,
    #: its note and its variation stay in one breath -- which is how a printed
    #: book sets them and how the PGN was written.
    #:
    #: A move's **second** variation still opens a paragraph of its own. That
    #: is where run-in prose stops helping: two alternatives to the same move,
    #: nested inside one sentence, cannot be told apart while reading.
    #:
    #: A diagram always breaks the paragraph, because a figure is a block and
    #: no option changes that.
    run_in_prose: bool = False

    #: Draw the starting position of a game that begins from a set-up position,
    #: before its first move.
    #:
    #: An exercise or a study *is* that position, and it belongs to no move, so
    #: without this it could not be drawn at all -- an endgame book came out
    #: with zero diagrams and that is how this was found. Off by default: a
    #: collection of games played from the initial position has nothing to
    #: gain, and a template that wants it says so.
    diagram_start_position: bool = False


@dataclass
class TypesetResult:
    """A game rendered to XHTML, and what it contains."""

    html: str
    diagram_fens: list[str] = field(default_factory=list)
    move_count: int = 0
    variation_count: int = 0
    deepest_variation: int = 0


def typeset_game(
    game: Game,
    number: int,
    options: TypesetOptions | None = None,
    *,
    diagram_renderer=None,
) -> TypesetResult:
    """Render one game as a ``cb-game`` section.

    ``diagram_renderer`` is called as ``renderer(move) -> str`` wherever a
    diagram belongs and returns the figure markup. Passing ``None`` typesets the
    game without diagrams, which is what the index and preview paths want.
    """
    data = call(
        "layout.typeset_game",
        {
            "game": game,
            "number": number,
            "options": asdict(options or TypesetOptions()),
            "diagrams": diagram_renderer is not None,
        },
    )
    result = TypesetResult(**data)
    if diagram_renderer is not None:
        # The core leaves a number between NULs where each diagram belongs.
        figures = [diagram_renderer(fen) for fen in result.diagram_fens]
        result.html = re.sub("\0([0-9]+)\0", lambda m: figures[int(m[1])], result.html)
    return result
