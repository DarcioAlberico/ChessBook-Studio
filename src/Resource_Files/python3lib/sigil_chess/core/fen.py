"""FEN, X-FEN and EPD handling.

A book editor feeds this module hand-typed text, text pasted from websites, and
placements guessed from scanned diagrams. So parsing is deliberately lenient and
reports *structured* diagnostics instead of raising: the caller decides whether
an issue blocks the user or merely underlines the text.

Two ideas run through the module:

Leniency with bookkeeping
    A diagram in a book carries a placement, not a FEN. The other five fields
    are not in the picture. :func:`parse_fen` accepts a 1-, 4-, 5- or 6-field
    string and records every field it had to invent in
    :attr:`FenReport.inferred_fields`, so the UI never presents a guess as a
    reading. See chessbook/SPEC.md §6.3.

Errors versus warnings
    ``ERROR`` means the position cannot be used. ``WARNING`` means it is legal
    but suspect — shown as a squiggle, never a blocker.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

import chess

from sigil_chess._core import call

__all__ = [
    "EMPTY_BOARD_FEN",
    "ERROR",
    "STARTING_FEN",
    "STARTING_PLACEMENT",
    "WARNING",
    "EpdRecord",
    "FenIssue",
    "FenReport",
    "fen_from_placement",
    "infer_castling_from_placement",
    "parse_epd",
    "parse_fen",
    "placement_of",
    "validate_fen",
]


STARTING_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"


STARTING_PLACEMENT = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR"


EMPTY_BOARD_FEN = "8/8/8/8/8/8/8/8 w - - 0 1"


ERROR = "error"


WARNING = "warning"


@dataclass(frozen=True)
class FenIssue:
    """One diagnostic about a FEN.

    ``code`` is a stable dotted identifier — the UI keys off it for translation
    and for deciding which squares to highlight. ``message`` is English prose
    meant for logs and for a fallback tooltip.
    """

    code: str
    severity: str
    message: str
    field: str | None = None
    square: str | None = None

    @property
    def is_error(self) -> bool:
        return self.severity == ERROR

    def to_dict(self) -> dict[str, Any]:
        return {
            "code": self.code,
            "severity": self.severity,
            "message": self.message,
            "field": self.field,
            "square": self.square,
        }


@dataclass
class FenReport:
    """The result of parsing a FEN.

    ``normalized`` is ``None`` exactly when the input could not be understood
    well enough to rebuild a canonical string — that is, when a *syntax* error
    was found. A position that parses but is illegal still gets a normalized
    form, because the editor needs something to show while the user fixes it.
    """

    source: str
    normalized: str | None = None
    placement: str | None = None
    turn: str = "w"
    castling: str = "-"
    en_passant: str = "-"
    halfmove: int = 0
    fullmove: int = 1
    chess960: bool = False
    issues: list[FenIssue] = field(default_factory=list)
    inferred_fields: list[str] = field(default_factory=list)

    @property
    def ok(self) -> bool:
        """True when nothing error-level was found."""
        return not any(i.is_error for i in self.issues)

    @property
    def errors(self) -> list[FenIssue]:
        return [i for i in self.issues if i.severity == ERROR]

    @property
    def warnings(self) -> list[FenIssue]:
        return [i for i in self.issues if i.severity == WARNING]

    def board(self) -> chess.Board | None:
        """A ``chess.Board`` for this position, or ``None`` if unusable."""
        if self.normalized is None:
            return None
        import chess

        try:
            return chess.Board(self.normalized, chess960=self.chess960)
        except ValueError:
            return None

    def to_dict(self) -> dict[str, Any]:
        return {
            "source": self.source,
            "normalized": self.normalized,
            "placement": self.placement,
            "turn": self.turn,
            "castling": self.castling,
            "en_passant": self.en_passant,
            "halfmove": self.halfmove,
            "fullmove": self.fullmove,
            "chess960": self.chess960,
            "ok": self.ok,
            "issues": [i.to_dict() for i in self.issues],
            "inferred_fields": list(self.inferred_fields),
        }


def parse_fen(text: str, *, chess960: bool | None = None) -> FenReport:
    """Parse a FEN, X-FEN or bare placement into a :class:`FenReport`.

    Never raises. Accepts 1, 4, 5 or 6 fields; missing trailing fields are
    filled with defaults and listed in ``inferred_fields``.

    Set ``chess960`` to force Chess960 interpretation. Left at ``None``, it is
    detected from file-letter castling rights.
    """
    return _report(call("core.parse_fen", {"text": text or "", "chess960": chess960}))


def validate_fen(text: str, *, chess960: bool | None = None) -> FenReport:
    """Parse *and* check the position for legality.

    Adds the semantic checks of chessbook/SPEC.md §4.1 on top of
    :func:`parse_fen`: king count, adjacency, side-not-to-move in check, pawns
    on the back ranks, material limits, castling rights against actual king and
    rook placement, en passant coherence, and a reachability warning.
    """
    return _report(call("core.validate_fen", {"text": text or "", "chess960": chess960}))


def placement_of(text: str) -> str:
    """Return just the piece-placement field of *text*."""
    return call("core.placement_of", {"text": text or ""})


def fen_from_placement(
    placement: str,
    *,
    turn: str = "w",
    castling: str | None = None,
    en_passant: str = "-",
    halfmove: int = 0,
    fullmove: int = 1,
) -> str:
    """Build a full FEN from a placement plus explicit fields.

    ``castling=None`` derives the rights with
    :func:`infer_castling_from_placement` — the heuristic the diagram scanner
    uses when the image gives it nothing better.
    """
    return call(
        "core.fen_from_placement",
        {
            "placement": placement,
            "turn": turn,
            "castling": castling,
            "en_passant": en_passant,
            "halfmove": halfmove,
            "fullmove": fullmove,
        },
    )


def infer_castling_from_placement(placement: str) -> str:
    """Guess castling rights from where the kings and rooks stand.

    A king and rook still on their home squares are taken to imply the right.
    This is a guess and nothing more — callers must record it in
    ``inferred_fields`` so the interface can mark it as such.
    """
    return call("core.infer_castling", {"placement": placement})


@dataclass
class EpdRecord:
    """An EPD line: a position plus opcode/operand pairs.

    Exercise books lean on this format. ``operations`` keeps raw operand text
    per opcode; ``hmvc`` and ``fmvn`` are lifted out because they complete the
    FEN.
    """

    placement: str
    turn: str
    castling: str
    en_passant: str
    operations: dict[str, str] = field(default_factory=dict)
    issues: list[FenIssue] = field(default_factory=list)

    @property
    def ok(self) -> bool:
        return not any(i.is_error for i in self.issues)

    @property
    def fen(self) -> str:
        """The position as a 6-field FEN, using ``hmvc``/``fmvn`` when present."""
        halfmove = _safe_int(self.operations.get("hmvc"), 0)
        fullmove = _safe_int(self.operations.get("fmvn"), 1)
        return (
            f"{self.placement} {self.turn} {self.castling} "
            f"{self.en_passant} {halfmove} {fullmove}"
        )

    @property
    def identifier(self) -> str | None:
        """The ``id`` operand with quotes stripped, if any."""
        raw = self.operations.get("id")
        return _unquote(raw) if raw is not None else None

    @property
    def best_moves(self) -> list[str]:
        """SAN moves listed under ``bm``."""
        raw = self.operations.get("bm")
        return raw.split() if raw else []

    def to_dict(self) -> dict[str, Any]:
        return {
            "fen": self.fen,
            "placement": self.placement,
            "operations": dict(self.operations),
            "id": self.identifier,
            "best_moves": self.best_moves,
            "ok": self.ok,
            "issues": [i.to_dict() for i in self.issues],
        }


def parse_epd(text: str) -> EpdRecord:
    """Parse one EPD line. Never raises."""
    data = call("core.parse_epd", {"text": text or ""})
    record = data["record"]
    return EpdRecord(
        placement=record["placement"],
        turn=data["turn"],
        castling=data["castling"],
        en_passant=data["en_passant"],
        operations=record["operations"],
        issues=[FenIssue(**issue) for issue in record["issues"]],
    )


def _report(data: dict[str, Any]) -> FenReport:
    data.pop("ok")
    data["issues"] = [FenIssue(**issue) for issue in data["issues"]]
    return FenReport(**data)


def _safe_int(text: str | None, default: int) -> int:
    try:
        return int(_unquote(text)) if text is not None else default
    except ValueError:
        return default


def _unquote(text: str) -> str:
    text = text.strip()
    return text[1:-1] if len(text) >= 2 and text[0] == text[-1] == '"' else text
