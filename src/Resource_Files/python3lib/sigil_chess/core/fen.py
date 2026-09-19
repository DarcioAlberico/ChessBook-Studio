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

import re
from dataclasses import dataclass, field
from typing import Any

import chess

__all__ = [
    "EMPTY_BOARD_FEN",
    "ERROR",
    "STARTING_FEN",
    "STARTING_PLACEMENT",
    "WARNING",
    "EpdRecord",
    "FenIssue",
    "FenReport",
    "epd_to_fen",
    "fen_from_placement",
    "infer_castling_from_placement",
    "normalize_fen",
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

_PIECE_CHARS = "pnbrqkPNBRQK"
_RANK_RE = re.compile(r"^[pnbrqkPNBRQK1-8]+$")
_EP_RE = re.compile(r"^[a-h][36]$")
_STANDARD_CASTLING_RE = re.compile(r"^[KQkq]*$")
_XFEN_CASTLING_RE = re.compile(r"^[A-Ha-hKQkq]*$")

#: Castling flag -> (king square, rook square) for standard chess.
_CASTLING_HOMES = {
    "K": ("e1", "h1"),
    "Q": ("e1", "a1"),
    "k": ("e8", "h8"),
    "q": ("e8", "a8"),
}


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
    report = FenReport(source=text)
    cleaned = (text or "").strip()

    if not cleaned:
        report.issues.append(
            FenIssue("fen.empty", ERROR, "FEN is empty.", field="fen")
        )
        return report

    # Some sources wrap the FEN in quotes (PGN headers, EPD operands).
    if len(cleaned) >= 2 and cleaned[0] == cleaned[-1] and cleaned[0] in "\"'":
        cleaned = cleaned[1:-1].strip()

    parts = cleaned.split()
    if len(parts) not in (1, 4, 5, 6):
        report.issues.append(
            FenIssue(
                "fen.field_count",
                ERROR,
                f"A FEN has 1, 4, 5 or 6 fields; found {len(parts)}.",
                field="fen",
            )
        )
        return report

    placement = _parse_placement(parts[0], report)
    if placement is None:
        return report
    report.placement = placement

    if len(parts) == 1:
        report.inferred_fields.extend(
            ["turn", "castling", "en_passant", "halfmove", "fullmove"]
        )
        report.castling = infer_castling_from_placement(placement)
    else:
        _parse_turn(parts[1], report)
        _parse_castling(parts[2], report, chess960=chess960)
        _parse_en_passant(parts[3], report)
        if len(parts) >= 5:
            _parse_clock(parts[4], report, "halfmove")
        else:
            report.inferred_fields.append("halfmove")
        if len(parts) == 6:
            _parse_clock(parts[5], report, "fullmove")
        else:
            report.inferred_fields.append("fullmove")

    if chess960 is not None:
        report.chess960 = chess960

    if report.errors:
        # Syntax was bad enough that a canonical string would be a lie.
        return report

    report.normalized = (
        f"{report.placement} {report.turn} {report.castling} "
        f"{report.en_passant} {report.halfmove} {report.fullmove}"
    )
    return report


def validate_fen(text: str, *, chess960: bool | None = None) -> FenReport:
    """Parse *and* check the position for legality.

    Adds the semantic checks of chessbook/SPEC.md §4.1 on top of
    :func:`parse_fen`: king count, adjacency, side-not-to-move in check, pawns
    on the back ranks, material limits, castling rights against actual king and
    rook placement, en passant coherence, and a reachability warning.
    """
    report = parse_fen(text, chess960=chess960)
    if report.normalized is None:
        return report

    board = report.board()
    if board is None:
        report.issues.append(
            FenIssue(
                "fen.unreadable",
                ERROR,
                "The position could not be reconstructed from this FEN.",
                field="fen",
            )
        )
        return report

    kings_adjacent = _check_kings(board, report)
    _check_pawns(board, report)
    _check_material(board, report)
    _check_castling_rights(report)
    _check_en_passant(board, report)
    _check_status_flags(board, report, kings_adjacent=kings_adjacent)
    _check_reachability(board, report)
    return report


def normalize_fen(text: str, *, chess960: bool | None = None) -> str:
    """Return the canonical 6-field form of *text*.

    Raises :class:`ValueError` when the input cannot be parsed. Use
    :func:`parse_fen` when you want diagnostics instead of an exception.
    """
    report = parse_fen(text, chess960=chess960)
    if report.normalized is None:
        detail = "; ".join(i.message for i in report.errors) or "unparseable FEN"
        raise ValueError(detail)
    return report.normalized


def placement_of(text: str) -> str:
    """Return just the piece-placement field of *text*."""
    report = parse_fen(text)
    if report.placement is None:
        detail = "; ".join(i.message for i in report.errors) or "unparseable FEN"
        raise ValueError(detail)
    return report.placement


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
    report = parse_fen(placement.split()[0] if placement.strip() else "")
    if report.placement is None:
        detail = "; ".join(i.message for i in report.errors) or "unparseable placement"
        raise ValueError(detail)
    if castling is None:
        castling = infer_castling_from_placement(report.placement)
    return f"{report.placement} {turn} {castling or '-'} {en_passant} {halfmove} {fullmove}"


def infer_castling_from_placement(placement: str) -> str:
    """Guess castling rights from where the kings and rooks stand.

    A king and rook still on their home squares are taken to imply the right.
    This is a guess and nothing more — callers must record it in
    ``inferred_fields`` so the interface can mark it as such.
    """
    try:
        board = chess.Board(f"{placement} w - - 0 1")
    except ValueError:
        return "-"
    rights = "".join(
        flag
        for flag, (king_sq, rook_sq) in _CASTLING_HOMES.items()
        if _has_piece(board, king_sq, chess.KING, flag.isupper())
        and _has_piece(board, rook_sq, chess.ROOK, flag.isupper())
    )
    return rights or "-"


# --------------------------------------------------------------------------
# EPD — used by puzzle and endgame books
# --------------------------------------------------------------------------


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
    cleaned = (text or "").strip()
    parts = cleaned.split(None, 4)
    if len(parts) < 4:
        return EpdRecord(
            placement="",
            turn="w",
            castling="-",
            en_passant="-",
            issues=[
                FenIssue(
                    "epd.truncated",
                    ERROR,
                    "An EPD needs at least placement, side to move, castling and en passant.",
                    field="epd",
                )
            ],
        )

    head = " ".join(parts[:4])
    report = parse_fen(head)
    record = EpdRecord(
        placement=report.placement or "",
        turn=report.turn,
        castling=report.castling,
        en_passant=report.en_passant,
        issues=list(report.issues),
    )
    if len(parts) == 5:
        record.operations = _parse_epd_operations(parts[4])
    return record


def epd_to_fen(text: str) -> str:
    """Shorthand: EPD line in, 6-field FEN out."""
    record = parse_epd(text)
    if not record.ok:
        detail = "; ".join(i.message for i in record.issues if i.is_error)
        raise ValueError(detail or "unparseable EPD")
    return record.fen


# --------------------------------------------------------------------------
# Field parsing
# --------------------------------------------------------------------------


def _parse_placement(raw: str, report: FenReport) -> str | None:
    ranks = raw.split("/")
    if len(ranks) != 8:
        report.issues.append(
            FenIssue(
                "placement.rank_count",
                ERROR,
                f"Placement must have 8 ranks separated by '/'; found {len(ranks)}.",
                field="placement",
            )
        )
        return None

    canonical: list[str] = []
    for index, rank in enumerate(ranks):
        rank_name = 8 - index
        if not rank:
            report.issues.append(
                FenIssue(
                    "placement.empty_rank",
                    ERROR,
                    f"Rank {rank_name} is empty.",
                    field="placement",
                )
            )
            return None
        if not _RANK_RE.match(rank):
            bad = sorted({c for c in rank if c not in _PIECE_CHARS and not c.isdigit()})
            report.issues.append(
                FenIssue(
                    "placement.bad_character",
                    ERROR,
                    f"Rank {rank_name} contains {', '.join(repr(c) for c in bad)}.",
                    field="placement",
                )
            )
            return None

        squares = 0
        run = 0
        out: list[str] = []
        had_run = False
        for char in rank:
            if char.isdigit():
                if run:
                    had_run = True
                run += int(char)
                squares += int(char)
            else:
                if run:
                    out.append(str(run))
                    run = 0
                out.append(char)
                squares += 1
        if run:
            out.append(str(run))

        if squares != 8:
            report.issues.append(
                FenIssue(
                    "placement.rank_width",
                    ERROR,
                    f"Rank {rank_name} covers {squares} squares instead of 8.",
                    field="placement",
                )
            )
            return None
        if had_run:
            # "44" instead of "8" — seen in the wild, accepted and rewritten.
            report.issues.append(
                FenIssue(
                    "placement.non_canonical_run",
                    WARNING,
                    f"Rank {rank_name} uses consecutive digits; normalized.",
                    field="placement",
                )
            )
        canonical.append("".join(out))

    return "/".join(canonical)


def _parse_turn(raw: str, report: FenReport) -> None:
    lowered = raw.lower()
    if lowered in ("w", "b"):
        report.turn = lowered
        return
    report.issues.append(
        FenIssue(
            "turn.invalid",
            ERROR,
            f"Side to move must be 'w' or 'b'; found {raw!r}.",
            field="turn",
        )
    )


def _parse_castling(raw: str, report: FenReport, *, chess960: bool | None) -> None:
    if raw == "-":
        report.castling = "-"
        return

    if _STANDARD_CASTLING_RE.match(raw):
        seen: list[str] = []
        for flag in raw:
            if flag in seen:
                report.issues.append(
                    FenIssue(
                        "castling.duplicate",
                        WARNING,
                        f"Castling flag {flag!r} appears more than once.",
                        field="castling",
                    )
                )
                continue
            seen.append(flag)
        # Canonical order is KQkq regardless of how it arrived.
        report.castling = "".join(f for f in "KQkq" if f in seen) or "-"
        return

    if _XFEN_CASTLING_RE.match(raw):
        # File letters mean Shredder-FEN / X-FEN, so this is a Chess960 game.
        report.castling = raw
        if chess960 is None:
            report.chess960 = True
        return

    report.issues.append(
        FenIssue(
            "castling.invalid",
            ERROR,
            f"Castling field must be '-' or a combination of KQkq; found {raw!r}.",
            field="castling",
        )
    )


def _parse_en_passant(raw: str, report: FenReport) -> None:
    if raw == "-":
        report.en_passant = "-"
        return
    lowered = raw.lower()
    if _EP_RE.match(lowered):
        report.en_passant = lowered
        return
    if re.match(r"^[a-h][1-8]$", lowered):
        report.issues.append(
            FenIssue(
                "en_passant.wrong_rank",
                ERROR,
                f"An en passant square is on rank 3 or 6; found {raw!r}.",
                field="en_passant",
                square=lowered,
            )
        )
        return
    report.issues.append(
        FenIssue(
            "en_passant.invalid",
            ERROR,
            f"En passant field must be '-' or a square like 'e3'; found {raw!r}.",
            field="en_passant",
        )
    )


def _parse_clock(raw: str, report: FenReport, which: str) -> None:
    try:
        value = int(raw)
    except ValueError:
        report.issues.append(
            FenIssue(
                f"{which}.invalid",
                WARNING,
                f"{which.capitalize()} counter must be a number; found {raw!r}. Using default.",
                field=which,
            )
        )
        report.inferred_fields.append(which)
        return

    minimum = 1 if which == "fullmove" else 0
    if value < minimum:
        report.issues.append(
            FenIssue(
                f"{which}.out_of_range",
                WARNING,
                f"{which.capitalize()} counter must be at least {minimum}; found {value}.",
                field=which,
            )
        )
        value = minimum
    setattr(report, which, value)


# --------------------------------------------------------------------------
# Semantic checks
# --------------------------------------------------------------------------


def _check_kings(board: chess.Board, report: FenReport) -> bool:
    """Check king count and adjacency. Returns True when the kings touch."""
    adjacent = False
    for color, name in ((chess.WHITE, "White"), (chess.BLACK, "Black")):
        kings = list(board.pieces(chess.KING, color))
        if not kings:
            report.issues.append(
                FenIssue(
                    "kings.missing",
                    ERROR,
                    f"{name} has no king.",
                    field="placement",
                )
            )
        elif len(kings) > 1:
            report.issues.append(
                FenIssue(
                    "kings.too_many",
                    ERROR,
                    f"{name} has {len(kings)} kings.",
                    field="placement",
                    square=chess.square_name(kings[0]),
                )
            )

    white = board.king(chess.WHITE)
    black = board.king(chess.BLACK)
    if white is not None and black is not None:
        distance = max(
            abs(chess.square_file(white) - chess.square_file(black)),
            abs(chess.square_rank(white) - chess.square_rank(black)),
        )
        if distance <= 1:
            adjacent = True
            report.issues.append(
                FenIssue(
                    "kings.adjacent",
                    ERROR,
                    "The kings stand next to each other.",
                    field="placement",
                    square=chess.square_name(white),
                )
            )
    return adjacent


def _check_pawns(board: chess.Board, report: FenReport) -> None:
    back_ranks = chess.BB_RANK_1 | chess.BB_RANK_8
    for square in chess.scan_forward(board.pawns & back_ranks):
        piece = board.piece_at(square)
        colour = "White" if piece and piece.color == chess.WHITE else "Black"
        report.issues.append(
            FenIssue(
                "pawns.on_back_rank",
                ERROR,
                f"A {colour.lower()} pawn stands on {chess.square_name(square)}.",
                field="placement",
                square=chess.square_name(square),
            )
        )

    for color, name in ((chess.WHITE, "White"), (chess.BLACK, "Black")):
        count = len(board.pieces(chess.PAWN, color))
        if count > 8:
            report.issues.append(
                FenIssue(
                    "pawns.too_many",
                    ERROR,
                    f"{name} has {count} pawns.",
                    field="placement",
                )
            )


def _check_material(board: chess.Board, report: FenReport) -> None:
    for color, name in ((chess.WHITE, "White"), (chess.BLACK, "Black")):
        count = chess.popcount(board.occupied_co[color])
        if count > 16:
            report.issues.append(
                FenIssue(
                    "material.too_many_pieces",
                    ERROR,
                    f"{name} has {count} pieces.",
                    field="placement",
                )
            )


def _check_castling_rights(report: FenReport) -> None:
    if report.castling == "-" or report.chess960 or report.placement is None:
        return
    try:
        board = chess.Board(f"{report.placement} w - - 0 1")
    except ValueError:
        return

    for flag in report.castling:
        home = _CASTLING_HOMES.get(flag)
        if home is None:
            continue
        king_sq, rook_sq = home
        white = flag.isupper()
        side = "White" if white else "Black"
        if not _has_piece(board, king_sq, chess.KING, white):
            report.issues.append(
                FenIssue(
                    "castling.no_king",
                    ERROR,
                    f"Castling right {flag!r} needs the {side.lower()} king on {king_sq}.",
                    field="castling",
                    square=king_sq,
                )
            )
        elif not _has_piece(board, rook_sq, chess.ROOK, white):
            report.issues.append(
                FenIssue(
                    "castling.no_rook",
                    ERROR,
                    f"Castling right {flag!r} needs a {side.lower()} rook on {rook_sq}.",
                    field="castling",
                    square=rook_sq,
                )
            )


def _check_en_passant(board: chess.Board, report: FenReport) -> None:
    if report.en_passant == "-":
        return
    square = chess.parse_square(report.en_passant)
    rank = chess.square_rank(square)

    expected_turn = "b" if rank == 2 else "w"
    if report.turn != expected_turn:
        mover = "White" if rank == 2 else "Black"
        report.issues.append(
            FenIssue(
                "en_passant.wrong_side",
                ERROR,
                f"En passant square {report.en_passant} implies {mover} just moved, "
                f"so it would be {'Black' if rank == 2 else 'White'} to move.",
                field="en_passant",
                square=report.en_passant,
            )
        )
        return

    # The pawn that double-stepped sits one rank beyond the en passant square.
    pawn_square = chess.square(chess.square_file(square), 3 if rank == 2 else 4)
    pawn = board.piece_at(pawn_square)
    mover_color = chess.WHITE if rank == 2 else chess.BLACK
    if pawn is None or pawn.piece_type != chess.PAWN or pawn.color != mover_color:
        report.issues.append(
            FenIssue(
                "en_passant.no_pawn",
                ERROR,
                f"En passant square {report.en_passant} needs a pawn on "
                f"{chess.square_name(pawn_square)}.",
                field="en_passant",
                square=chess.square_name(pawn_square),
            )
        )


def _check_status_flags(
    board: chess.Board, report: FenReport, *, kings_adjacent: bool
) -> None:
    status = board.status()

    if status & chess.STATUS_OPPOSITE_CHECK:
        # Adjacent kings already explain this; do not say it twice.
        if not kings_adjacent:
            waiting = "White" if board.turn == chess.BLACK else "Black"
            report.issues.append(
                FenIssue(
                    "check.side_not_to_move",
                    ERROR,
                    f"{waiting} is in check but it is not {waiting}'s move.",
                    field="placement",
                )
            )

    if status & chess.STATUS_TOO_MANY_CHECKERS:
        report.issues.append(
            FenIssue(
                "check.too_many_checkers",
                ERROR,
                "More pieces give check than any single move could have created.",
                field="placement",
            )
        )

    if status & chess.STATUS_IMPOSSIBLE_CHECK:
        report.issues.append(
            FenIssue(
                "check.impossible",
                ERROR,
                "This check could not have arisen from a legal move.",
                field="placement",
            )
        )


def _check_reachability(board: chess.Board, report: FenReport) -> None:
    """Warn when the material could not have been produced by promotions.

    Every piece beyond the starting complement must come from a promoted pawn,
    and a side cannot promote more pawns than it is missing. Bishops count by
    square colour, since a second light-squared bishop is itself a promotion.
    """
    for color, name in ((chess.WHITE, "White"), (chess.BLACK, "Black")):
        pawns = len(board.pieces(chess.PAWN, color))
        extra = 0
        extra += max(0, len(board.pieces(chess.QUEEN, color)) - 1)
        extra += max(0, len(board.pieces(chess.ROOK, color)) - 2)
        extra += max(0, len(board.pieces(chess.KNIGHT, color)) - 2)

        bishops = board.pieces(chess.BISHOP, color)
        light = sum(1 for sq in bishops if chess.BB_SQUARES[sq] & chess.BB_LIGHT_SQUARES)
        dark = len(bishops) - light
        extra += max(0, light - 1) + max(0, dark - 1)

        promotions_available = 8 - pawns
        if extra > promotions_available:
            report.issues.append(
                FenIssue(
                    "material.unreachable",
                    WARNING,
                    f"{name} would need {extra} promotions but only {promotions_available} "
                    f"pawns are missing.",
                    field="placement",
                )
            )


# --------------------------------------------------------------------------
# Helpers
# --------------------------------------------------------------------------


def _has_piece(board: chess.Board, square_name: str, piece_type: int, white: bool) -> bool:
    piece = board.piece_at(chess.parse_square(square_name))
    color = chess.WHITE if white else chess.BLACK
    return piece is not None and piece.piece_type == piece_type and piece.color == color


def _parse_epd_operations(raw: str) -> dict[str, str]:
    """Split an EPD operation string into ``{opcode: operand text}``.

    Semicolons inside quoted operands do not end an operation, which matters
    for ``c0 "mate in 3; see note"``.
    """
    operations: dict[str, str] = {}
    buffer: list[str] = []
    in_quotes = False
    for char in raw:
        if char == '"':
            in_quotes = not in_quotes
            buffer.append(char)
        elif char == ";" and not in_quotes:
            _store_operation("".join(buffer), operations)
            buffer = []
        else:
            buffer.append(char)
    _store_operation("".join(buffer), operations)
    return operations


def _store_operation(chunk: str, operations: dict[str, str]) -> None:
    chunk = chunk.strip()
    if not chunk:
        return
    opcode, _, operand = chunk.partition(" ")
    operations[opcode.strip()] = operand.strip()


def _unquote(text: str) -> str:
    text = text.strip()
    if len(text) >= 2 and text[0] == text[-1] and text[0] in "\"'":
        return text[1:-1]
    return text


def _safe_int(text: str | None, default: int) -> int:
    if text is None:
        return default
    try:
        return int(_unquote(text))
    except ValueError:
        return default
