"""Changing the chapters of a book that already exists.

The chapters may be anybody's, so they are changed as text and nothing outside
the change is reformatted. The work is the core's: ``layout/placeholder.rs`` and
``layout/recover.rs``.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import asdict, dataclass

from sigil_chess._core import call
from sigil_chess.render.svg import RenderOptions

__all__ = [
    "FilledChapter",
    "RedrawnChapter",
    "append_diagram",
    "fill_placeholders",
    "is_protected",
    "restore_diagrams",
    "restore_headers",
]


@dataclass
class FilledChapter:
    """A chapter with diagrams put in."""

    text: str
    #: How many diagrams were placed.
    placed: int
    #: What the placeholders left alone say, for the author to correct.
    unreadable: list[str]
    #: ``file name -> SVG`` for every drawing the chapter now shows.
    drawings: dict[str, str]


@dataclass
class RedrawnChapter:
    """A chapter with the diagrams it had lost."""

    text: str
    placed: int
    #: What the stylesheet needs for them; empty when none was placed.
    css: str


def fill_placeholders(text: str, options: RenderOptions) -> FilledChapter | None:
    """Put a diagram where each ``[[FEN: ...]]`` stands; ``None`` without any.

    A figure never lands inside a paragraph or heading: the block around the
    placeholder is split, or the figure goes after it.
    """
    filled = call("layout.fill_placeholders", {"text": text, "options": asdict(options)})
    return filled and FilledChapter(**filled)


def append_diagram(text: str, fen: str, options: RenderOptions) -> FilledChapter:
    """Put a diagram at the end of a chapter; ``ValueError`` for a bad FEN."""
    return FilledChapter(
        **call("layout.append_diagram", {"text": text, "fen": fen, "options": asdict(options)})
    )


def is_protected(text: str) -> bool:
    """Whether a chapter still has headers a translation protected."""
    return call("layout.is_protected", {"text": text})


def restore_headers(text: str) -> tuple[str, int]:
    """Show the protected headers again; returns the chapter and how many."""
    text, restored = call("layout.restore_headers", {"text": text})
    return text, restored


def restore_diagrams(text: str) -> RedrawnChapter:
    """Put a Chess Merida diagram under every game header that has none."""
    return RedrawnChapter(**call("layout.restore_diagrams", {"text": text}))
