"""Numeric Annotation Glyphs.

PGN stores annotations as ``$14``; a book must print ``⩲``. This module is the
table in between, plus the conversions books actually need: the inline suffixes
(``!``, ``?!``, ``!!``) that authors type, and the three output representations
required by chessbook/SPEC.md §3.4.

Three representations, because one is never enough
--------------------------------------------------
``unicode``
    What most readers can show. Preferred output.
``ascii``
    Plain-text fallback (``+/=`` for ``⩲``). Used in PGN export and in readers
    that cannot be trusted with the mathematical operators block.
``needs_glyph``
    Some Chess Informant symbols — compensation, time trouble — have no Unicode
    code point at all. Printing an approximation would be wrong, so these are
    flagged and the layout engine emits a font glyph or inline SVG instead.

Codes 0–139 follow the PGN standard. 140–146 are the Informant/ChessBase
extensions that appear in published books.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from sigil_chess._core import call

__all__ = [
    "MOVE_SUFFIX_NAGS",
    "Nag",
    "format_nags",
    "is_move_assessment",
    "is_position_assessment",
    "known_nags",
    "nag",
    "nags_from_suffix",
    "split_suffix",
    "symbol",
]


# Annotation categories, used by the layout engine to decide spacing: a move
# assessment hugs the move it follows, a position assessment stands apart.
MOVE = "move"


POSITION = "position"


OTHER = "other"


@dataclass(frozen=True)
class Nag:
    """One numeric annotation glyph."""

    code: int
    unicode: str
    ascii: str
    description: str
    kind: str = OTHER
    needs_glyph: bool = False

    @property
    def pgn(self) -> str:
        return f"${self.code}"

    @property
    def has_symbol(self) -> bool:
        """True when this NAG has something a book can actually print.

        Most codes above $23 carry a description but no printed mark — ``$24``
        means "White has a slight space advantage" and appears in no book as a
        glyph. Typesetting skips those; they belong in a tooltip.
        """
        return bool(self.unicode or self.ascii)

    def render(self, style: str = "unicode") -> str:
        """Return this NAG in *style*: ``unicode``, ``ascii`` or ``pgn``."""
        if style == "pgn":
            return self.pgn
        if style == "ascii":
            return self.ascii or self.pgn
        if self.needs_glyph or not self.unicode:
            return self.ascii or self.pgn
        return self.unicode

    def to_dict(self) -> dict[str, Any]:
        return {
            "code": self.code,
            "unicode": self.unicode,
            "ascii": self.ascii,
            "description": self.description,
            "kind": self.kind,
            "needs_glyph": self.needs_glyph,
        }


#: Inline suffixes an author types, in longest-first order so that "!!" beats "!".
MOVE_SUFFIX_NAGS: tuple[tuple[str, int], ...] = (
    ("!!", 3),
    ("??", 4),
    ("!?", 5),
    ("?!", 6),
    ("!", 1),
    ("?", 2),
)


def nag(code: int) -> Nag | None:
    """Return the :class:`Nag` for *code*, or ``None`` if it has no meaning."""
    return _TABLE.get(code)


def known_nags() -> dict[int, Nag]:
    """A copy of the whole table, keyed by code."""
    return dict(_TABLE)


def symbol(code: int, style: str = "unicode") -> str:
    """Render a single NAG code. Unknown codes come back as ``$N``."""
    entry = _TABLE.get(code)
    return entry.render(style) if entry else f"${code}"


def format_nags(codes: list[int] | tuple[int, ...], style: str = "unicode") -> str:
    """Render a list of NAG codes in the order books print them.

    Move assessments come first and attach to the move; position assessments
    follow.

    Known codes with no printable symbol are dropped — a book does not set
    "$24" in its text. Codes we do not recognise are kept in their ``$N`` form,
    because losing an annotation silently is worse than showing a raw code.
    """
    return call("core.format_nags", {"codes": codes, "style": style})


def nags_from_suffix(suffix: str) -> list[int]:
    """Turn ``"!?"`` into ``[5]``. Unrecognised text yields an empty list."""
    return call("core.nags_from_suffix", {"text": suffix})


def split_suffix(san: str) -> tuple[str, list[int]]:
    """Split a SAN token from its trailing annotation.

    ``"Nf3!?"`` becomes ``("Nf3", [5])``. Check and mate marks stay on the move,
    since they are part of the notation rather than an assessment.
    """
    body, nags = call("core.split_suffix", {"text": san})
    return body, nags


def is_move_assessment(code: int) -> bool:
    entry = _TABLE.get(code)
    return entry is not None and entry.kind == MOVE


def is_position_assessment(code: int) -> bool:
    entry = _TABLE.get(code)
    return entry is not None and entry.kind == POSITION


_TABLE: dict[int, Nag] = {row["code"]: Nag(**row) for row in call("core.known_nags")}
