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

import re
from dataclasses import dataclass
from typing import Any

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
    "suffix_from_nags",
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


def _build_table() -> dict[int, Nag]:
    table: dict[int, Nag] = {}

    def add(code, uni, asc, desc, kind=OTHER, needs_glyph=False):
        table[code] = Nag(code, uni, asc, desc, kind, needs_glyph)

    def pair(code, desc, uni_w="", uni_b="", asc_w="", asc_b="", kind=POSITION,
             needs_glyph=False):
        """Add the White/Black pair at *code* and *code+1*."""
        add(code, uni_w, asc_w, f"White {desc}", kind, needs_glyph)
        add(code + 1, uni_b, asc_b, f"Black {desc}", kind, needs_glyph)

    # -- Move assessments ---------------------------------------------------
    add(0, "", "", "null annotation")
    add(1, "!", "!", "good move", MOVE)
    add(2, "?", "?", "poor move", MOVE)
    add(3, "‼", "!!", "very good move", MOVE)
    add(4, "⁇", "??", "very poor move", MOVE)
    add(5, "⁉", "!?", "speculative move", MOVE)
    add(6, "⁈", "?!", "questionable move", MOVE)
    add(7, "□", "[]", "forced move; all others lose quickly", MOVE)
    add(8, "□", "[]", "singular move; no reasonable alternative", MOVE)
    add(9, "", "", "worst move", MOVE)

    # -- Position assessments ----------------------------------------------
    add(10, "=", "=", "drawish position", POSITION)
    add(11, "=", "=", "equal chances, quiet position", POSITION)
    add(12, "=", "=", "equal chances, active position", POSITION)
    add(13, "∞", "unclear", "unclear position", POSITION)

    pair(14, "has a slight advantage", "⩲", "⩱", "+/=", "=/+")
    pair(16, "has a moderate advantage", "±", "∓", "+/-", "-/+")
    pair(18, "has a decisive advantage", "+−", "−+", "+-", "-+")
    pair(20, "has a crushing advantage", "+−−", "−−+", "+--", "--+")
    pair(22, "is in zugzwang", "⊙", "⊙", "(zz)", "(zz)")

    pair(24, "has a slight space advantage")
    pair(26, "has a moderate space advantage", "○", "○", "(sp)", "(sp)")
    pair(28, "has a decisive space advantage")

    pair(30, "has a slight development advantage")
    pair(32, "has a moderate development advantage", "⟳", "⟳", "(dev)", "(dev)")
    pair(34, "has a decisive development advantage")

    pair(36, "has the initiative", "→", "→", "->", "->")
    pair(38, "has a lasting initiative")
    pair(40, "has the attack", "↑", "↑", "^", "^")

    pair(42, "has insufficient compensation for the material deficit")
    # The Informant compensation symbol has no Unicode code point.
    pair(44, "has sufficient compensation for the material deficit",
         "", "", "=/inf", "=/inf", needs_glyph=True)
    pair(46, "has more than adequate compensation for the material deficit")

    pair(48, "has a slight centre control advantage")
    pair(50, "has a moderate centre control advantage")
    pair(52, "has a decisive centre control advantage")
    pair(54, "has a slight kingside control advantage")
    pair(56, "has a moderate kingside control advantage")
    pair(58, "has a decisive kingside control advantage")
    pair(60, "has a slight queenside control advantage")
    pair(62, "has a moderate queenside control advantage")
    pair(64, "has a decisive queenside control advantage")
    pair(66, "has a vulnerable first rank")
    pair(68, "has a well protected first rank")
    pair(70, "has a poorly protected king")
    pair(72, "has a well protected king")
    pair(74, "has a poorly placed king")
    pair(76, "has a well placed king")
    pair(78, "has a very weak pawn structure")
    pair(80, "has a moderately weak pawn structure")
    pair(82, "has a moderately strong pawn structure")
    pair(84, "has a very strong pawn structure")
    pair(86, "has poor knight placement")
    pair(88, "has good knight placement")
    pair(90, "has poor bishop placement")
    pair(92, "has good bishop placement")
    pair(94, "has poor rook placement")
    pair(96, "has good rook placement")
    pair(98, "has poor queen placement")
    pair(100, "has good queen placement")
    pair(102, "has poor piece coordination")
    pair(104, "has good piece coordination")
    pair(106, "has played the opening very poorly")
    pair(108, "has played the opening poorly")
    pair(110, "has played the opening well")
    pair(112, "has played the opening very well")
    pair(114, "has played the middlegame very poorly")
    pair(116, "has played the middlegame poorly")
    pair(118, "has played the middlegame well")
    pair(120, "has played the middlegame very well")
    pair(122, "has played the ending very poorly")
    pair(124, "has played the ending poorly")
    pair(126, "has played the ending well")
    pair(128, "has played the ending very well")
    pair(130, "has slight counterplay")
    pair(132, "has moderate counterplay", "⇆", "⇆", "<=>", "<=>")
    pair(134, "has decisive counterplay")
    # The clock symbol used for time trouble is not in Unicode either.
    pair(136, "has moderate time control pressure", "", "", "(t)", "(t)",
         needs_glyph=True)
    pair(138, "has severe time control pressure", "", "", "(tt)", "(tt)",
         needs_glyph=True)

    # -- Informant / ChessBase extensions ----------------------------------
    add(140, "∆", "with the idea", "with the idea", OTHER)
    add(141, "∇", "aimed against", "aimed against", OTHER)
    add(142, "⌓", "better is", "better is", OTHER)
    add(143, "≤", "worse is", "worse is", OTHER)
    add(144, "=", "equivalent is", "equivalent is", OTHER)
    add(145, "RR", "RR", "editorial comment", OTHER)
    add(146, "N", "N", "novelty", OTHER)

    return table


_TABLE = _build_table()

#: Inline suffixes an author types, in longest-first order so that "!!" beats "!".
MOVE_SUFFIX_NAGS: tuple[tuple[str, int], ...] = (
    ("!!", 3),
    ("??", 4),
    ("!?", 5),
    ("?!", 6),
    ("!", 1),
    ("?", 2),
)

_SUFFIX_RE = re.compile(r"(?:!!|\?\?|!\?|\?!|!|\?)+$")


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
    ordered = sorted(codes, key=lambda c: (0 if is_move_assessment(c) else 1, c))
    parts: list[str] = []
    for code in ordered:
        entry = _TABLE.get(code)
        if entry is None:
            parts.append(f"${code}")
        elif entry.has_symbol:
            parts.append(entry.render(style))
    return "".join(parts)


def nags_from_suffix(suffix: str) -> list[int]:
    """Turn ``"!?"`` into ``[5]``. Unrecognised text yields an empty list."""
    codes: list[int] = []
    rest = suffix.strip()
    while rest:
        for token, code in MOVE_SUFFIX_NAGS:
            if rest.startswith(token):
                codes.append(code)
                rest = rest[len(token) :]
                break
        else:
            break
    return codes


def suffix_from_nags(codes: list[int] | tuple[int, ...]) -> str:
    """Turn ``[5]`` back into ``"!?"``. Non-suffix NAGs are ignored."""
    reverse = {code: token for token, code in MOVE_SUFFIX_NAGS}
    return "".join(reverse[c] for c in codes if c in reverse)


def split_suffix(san: str) -> tuple[str, list[int]]:
    """Split a SAN token from its trailing annotation.

    ``"Nf3!?"`` becomes ``("Nf3", [5])``. Check and mate marks stay on the move,
    since they are part of the notation rather than an assessment.
    """
    match = _SUFFIX_RE.search(san)
    if not match:
        return san, []
    return san[: match.start()], nags_from_suffix(match.group())


def is_move_assessment(code: int) -> bool:
    entry = _TABLE.get(code)
    return entry is not None and entry.kind == MOVE


def is_position_assessment(code: int) -> bool:
    entry = _TABLE.get(code)
    return entry is not None and entry.kind == POSITION
