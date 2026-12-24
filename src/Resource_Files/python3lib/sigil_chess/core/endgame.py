"""Endgame classification by material.

An index of endings is what turns a games collection into a study tool: a reader
working on rook endings wants the twelve games in the book that reached one, not
to page through all two hundred. Published practice indexes them by the material
left on the board — ``R+P vs R``, ``B vs N``, ``Q vs R+P`` — grouped into
families, and that is what this module produces.

Two decisions worth recording.

**Where the endgame starts.** Speelman's definition is used: a position is an
endgame when *each* side has 13 points or less of non-pawn material, counting
Q=9, R=5, B=N=3. Queen and rook (14) is still a middlegame; two rooks and a
minor (13) is an ending. It is a convention rather than a truth, but it is a
published one, it is cheap to compute, and it does not need an engine to
disagree with.

**The stronger side goes first.** ``R+P vs R``, never ``R vs R+P`` — that is how
every endgame manual writes it, and an index sorted the other way would split
the same ending across two entries. When material is level, White goes first.

Positions are read from the ``fen_after`` each move already carries, so
classifying a book costs a scan of strings rather than a replay.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass

from sigil_chess.core.game import Game

__all__ = [
    "ENDGAME_POINTS",
    "FAMILY_NAMES",
    "EndgameResult",
    "Material",
    "classify_endgame",
    "material_from_fen",
]

#: Speelman's threshold: at or below this in non-pawn material, per side.
ENDGAME_POINTS = 13

_VALUES = {"q": 9, "r": 5, "b": 3, "n": 3}

#: Family identifiers in the order an index presents them — simplest ending
#: first, which is also the order an endgame manual teaches them.
FAMILY_NAMES: dict[str, str] = {
    "pawn": "Pawn endings",
    "knight": "Knight endings",
    "bishop": "Bishop endings",
    "bishop-knight": "Bishop against knight",
    "minor": "Minor piece endings",
    "rook": "Rook endings",
    "rook-minor": "Rook and minor piece",
    "queen": "Queen endings",
    "queen-minor": "Queen and minor piece",
    "queen-rook": "Queen and rook",
    "mixed": "Mixed material",
    "bare": "Bare king",
}


@dataclass(frozen=True)
class Material:
    """What one side has on the board, kings excluded."""

    queens: int = 0
    rooks: int = 0
    bishops: int = 0
    knights: int = 0
    pawns: int = 0

    @property
    def points(self) -> int:
        """Non-pawn material, the number the endgame threshold tests."""
        return self.queens * 9 + self.rooks * 5 + (self.bishops + self.knights) * 3

    @property
    def total_points(self) -> int:
        return self.points + self.pawns

    @property
    def piece_count(self) -> int:
        """Non-pawn, non-king pieces."""
        return self.queens + self.rooks + self.bishops + self.knights

    @property
    def is_bare_king(self) -> bool:
        return self.piece_count == 0 and self.pawns == 0

    @property
    def code(self) -> str:
        """``2R+3P``, or ``K`` for a side with nothing but its king.

        Pieces run high to low, which is the order every endgame manual uses.
        A count prefix appears only when there is more than one, so a single
        rook is ``R`` and never ``1R``.
        """
        parts = [
            f"{count}{letter}" if count > 1 else letter
            for count, letter in (
                (self.queens, "Q"),
                (self.rooks, "R"),
                (self.bishops, "B"),
                (self.knights, "N"),
                (self.pawns, "P"),
            )
            if count
        ]
        return "+".join(parts) if parts else "K"

    def to_dict(self) -> dict[str, int]:
        return {
            "queens": self.queens,
            "rooks": self.rooks,
            "bishops": self.bishops,
            "knights": self.knights,
            "pawns": self.pawns,
        }

    @classmethod
    def from_dict(cls, data: dict) -> Material:
        return cls(
            queens=int(data.get("queens", 0)),
            rooks=int(data.get("rooks", 0)),
            bishops=int(data.get("bishops", 0)),
            knights=int(data.get("knights", 0)),
            pawns=int(data.get("pawns", 0)),
        )


@dataclass(frozen=True)
class EndgameResult:
    """The ending a game reached, if it reached one."""

    reached: bool = False
    code: str = ""
    family: str = ""
    ply: int = 0
    fen: str = ""
    white: Material = Material()
    black: Material = Material()
    #: ``white``, ``black`` or ``equal`` — which side the code names first.
    stronger: str = "equal"
    #: Bishops of opposite colours, the distinction that decides whether an
    #: ending is drawn. Only meaningful with exactly one bishop each.
    opposite_bishops: bool = False

    @property
    def move_number(self) -> int:
        """The move number a book would print for where the ending began."""
        return (self.ply + 1) // 2

    def to_dict(self) -> dict:
        return {
            "reached": self.reached,
            "code": self.code,
            "family": self.family,
            "ply": self.ply,
            "fen": self.fen,
            "white": self.white.to_dict(),
            "black": self.black.to_dict(),
            "stronger": self.stronger,
            "opposite_bishops": self.opposite_bishops,
        }

    @classmethod
    def from_dict(cls, data: dict) -> EndgameResult:
        return cls(
            reached=bool(data.get("reached", False)),
            code=data.get("code", ""),
            family=data.get("family", ""),
            ply=int(data.get("ply", 0)),
            fen=data.get("fen", ""),
            white=Material.from_dict(data.get("white") or {}),
            black=Material.from_dict(data.get("black") or {}),
            stronger=data.get("stronger", "equal"),
            opposite_bishops=bool(data.get("opposite_bishops", False)),
        )


def material_from_fen(fen: str) -> tuple[Material, Material]:
    """Count both sides straight out of the FEN's piece field."""
    board = (fen or "").split(" ", 1)[0]
    counts: dict[str, int] = {}
    for char in board:
        if char.isalpha():
            counts[char] = counts.get(char, 0) + 1

    def side(upper: bool) -> Material:
        def n(letter: str) -> int:
            return counts.get(letter.upper() if upper else letter, 0)

        return Material(n("q"), n("r"), n("b"), n("n"), n("p"))

    return side(True), side(False)


def classify_endgame(game: Game) -> EndgameResult:
    """Find the first endgame position of *game*'s main line.

    Returns a result with ``reached=False`` for a game that never simplified,
    which the index reports as such rather than dropping — a reader must be
    able to tell "no ending" from "not indexed".
    """
    for ply, fen in _main_line_positions(game):
        white, black = material_from_fen(fen)
        if white.points > ENDGAME_POINTS or black.points > ENDGAME_POINTS:
            continue
        return _describe(fen, ply, white, black)
    return EndgameResult()


# --------------------------------------------------------------------------
# Internals
# --------------------------------------------------------------------------


def _main_line_positions(game: Game):
    """Yield ``(ply, fen)`` along the main line, set-up position included.

    A study that starts from a diagram is already an ending at ply 0, so the
    starting position has to be offered. A game from the initial array cannot
    be, so it costs nothing to skip.
    """
    if game.start_fen:
        yield 0, game.start_fen
    for move in game.moves:
        if move.fen_after:
            yield move.ply, move.fen_after


def _describe(fen: str, ply: int, white: Material, black: Material) -> EndgameResult:
    stronger = _stronger_side(white, black)
    first, second = (white, black) if stronger != "black" else (black, white)
    code = f"{first.code} vs {second.code}"
    return EndgameResult(
        reached=True,
        code=code,
        family=_family(white, black),
        ply=ply,
        fen=fen,
        white=white,
        black=black,
        stronger=stronger,
        opposite_bishops=_opposite_bishops(fen, white, black),
    )


def _stronger_side(white: Material, black: Material) -> str:
    """Which side the code names first.

    Total material decides; a tie falls back to White, so ``R+P vs R+P`` is
    written from White's side rather than at random.
    """
    if white.total_points > black.total_points:
        return "white"
    if black.total_points > white.total_points:
        return "black"
    return "equal"


def _family(white: Material, black: Material) -> str:
    """Group the ending the way an endgame book chapters them."""
    if white.is_bare_king or black.is_bare_king:
        # One side has only a king. Naming this by the winner's pieces would
        # scatter K+Q v K across the queen and rook chapters; a reader looking
        # for basic mates wants them together.
        if white.piece_count == 0 and black.piece_count == 0:
            return "pawn"
        return "bare"

    queens = bool(white.queens + black.queens)
    rooks = bool(white.rooks + black.rooks)
    minors = bool(white.bishops + black.bishops + white.knights + black.knights)
    if queens or rooks:
        return _HEAVY_FAMILIES[queens, rooks, minors]
    return _minor_family(white, black) if minors else "pawn"


#: (queens, rooks, minor pieces) on the board -> the chapter.
_HEAVY_FAMILIES = {
    (True, True, True): "mixed",
    (True, True, False): "queen-rook",
    (True, False, True): "queen-minor",
    (True, False, False): "queen",
    (False, True, True): "rook-minor",
    (False, True, False): "rook",
}


def _minor_family(white: Material, black: Material) -> str:
    """The chapter of an ending with nothing heavier than a bishop."""
    bishops = white.bishops + black.bishops
    knights = white.knights + black.knights
    if bishops and knights:
        # One each per side is the classic bishop-against-knight ending; any
        # other mix is just "minor pieces".
        if white.piece_count == 1 and black.piece_count == 1:
            return "bishop-knight"
        return "minor"
    if bishops:
        return "bishop" if bishops <= 2 else "minor"
    return "knight" if knights <= 2 else "minor"


def _opposite_bishops(fen: str, white: Material, black: Material) -> bool:
    """True when each side has exactly one bishop and they run on unlike colours."""
    if white.bishops != 1 or black.bishops != 1:
        return False
    squares = {"B": None, "b": None}
    board = (fen or "").split(" ", 1)[0]
    for rank_index, rank in enumerate(board.split("/")):
        file_index = 0
        for char in rank:
            if char.isdigit():
                file_index += int(char)
                continue
            if char in squares:
                squares[char] = (rank_index + file_index) % 2
            file_index += 1
    if squares["B"] is None or squares["b"] is None:
        return False
    return squares["B"] != squares["b"]
