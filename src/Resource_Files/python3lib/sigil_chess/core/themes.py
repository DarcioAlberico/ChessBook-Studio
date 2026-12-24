"""Themes: what a game is *about*.

An index of themes is the one index a reader uses to study rather than to look
something up. The spec asks for it to be driven by the author's own marking —
a ``Theme`` tag on the game, a ``{[%theme sacrifice]}`` marker on a move, or the
NAG the annotator already wrote — and that is the primary source here.

On top of that there is a second, strictly optional source: themes the position
*proves*. A game that ends in ``#`` ended in mate; a SAN of ``b8=N`` is an
underpromotion; a check delivered by a piece other than the one that moved is
discovered. None of these needs an engine or a judgement call, so deriving them
adds real entries to the index without inventing anything.

What is deliberately **not** derived is anything requiring evaluation.
"Sacrifice" is the obvious temptation and the obvious trap: material given up
and returned six moves later is a combination, material given up and lost is a
blunder, and telling them apart needs an engine or an annotator. So a sacrifice
enters the index only when a human said so — through a marker, or through the
compensation NAGs ($44–$47) an annotator writes for exactly this.

Every tag records its ``origin``, so a book can index only what the author
marked, and a reader can tell the difference.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import re
import unicodedata
from dataclasses import dataclass

import chess

from sigil_chess.core.endgame import classify_endgame
from sigil_chess.core.game import Game

__all__ = [
    "THEMES",
    "THEME_TAGS",
    "Theme",
    "ThemeTag",
    "collect_themes",
    "theme_name",
]

#: PGN tags read as a comma or semicolon separated list of themes.
THEME_TAGS = ("Theme", "Themes", "ChessBookThemes")

#: Comment markers read the same way: ``{[%theme sacrifice,pin]}``.
_THEME_MARKERS = ("theme", "themes")

#: A game of this many moves or fewer, decisively won, is a miniature — the
#: traditional chapter of short brilliancies.
MINIATURE_MOVES = 25

TACTICAL = "tactical"
STRATEGIC = "strategic"
ENDGAME = "endgame"
FORM = "form"


@dataclass(frozen=True)
class Theme:
    """One entry of the theme catalogue."""

    identifier: str
    name: str
    category: str = TACTICAL


def _catalogue(*rows: tuple[str, str, str]) -> dict[str, Theme]:
    return {row[0]: Theme(*row) for row in rows}


#: The themes with a canonical name. Anything else an author writes is kept
#: verbatim rather than dropped — a book about a theme this table never heard of
#: must still be able to index it.
THEMES: dict[str, Theme] = _catalogue(
    # -- Tactical ---------------------------------------------------------
    ("checkmate", "Checkmate", TACTICAL),
    ("back-rank-mate", "Back rank mate", TACTICAL),
    ("smothered-mate", "Smothered mate", TACTICAL),
    ("stalemate", "Stalemate", TACTICAL),
    ("discovered-check", "Discovered check", TACTICAL),
    ("double-check", "Double check", TACTICAL),
    ("sacrifice", "Sacrifice", TACTICAL),
    ("compensation", "Compensation for material", TACTICAL),
    ("attack", "Attack on the king", TACTICAL),
    ("counterplay", "Counterplay", TACTICAL),
    ("initiative", "Initiative", TACTICAL),
    ("pin", "Pin", TACTICAL),
    ("fork", "Fork", TACTICAL),
    ("skewer", "Skewer", TACTICAL),
    ("deflection", "Deflection", TACTICAL),
    ("decoy", "Decoy", TACTICAL),
    ("zwischenzug", "Zwischenzug", TACTICAL),
    ("perpetual-check", "Perpetual check", TACTICAL),
    # -- Strategic --------------------------------------------------------
    ("zugzwang", "Zugzwang", STRATEGIC),
    ("space", "Space advantage", STRATEGIC),
    ("development", "Lead in development", STRATEGIC),
    ("weak-pawns", "Weak pawn structure", STRATEGIC),
    ("weak-king", "Exposed king", STRATEGIC),
    ("back-rank-weakness", "Weak back rank", STRATEGIC),
    ("opposite-castling", "Castling on opposite wings", STRATEGIC),
    ("passed-pawn", "Passed pawn", STRATEGIC),
    ("isolated-pawn", "Isolated pawn", STRATEGIC),
    ("outpost", "Outpost", STRATEGIC),
    ("bishop-pair", "Bishop pair", STRATEGIC),
    ("novelty", "Opening novelty", STRATEGIC),
    # -- Endgame ----------------------------------------------------------
    ("promotion", "Promotion", ENDGAME),
    ("underpromotion", "Underpromotion", ENDGAME),
    ("opposite-bishops", "Opposite-coloured bishops", ENDGAME),
    ("endgame-technique", "Endgame technique", ENDGAME),
    # -- Form -------------------------------------------------------------
    ("miniature", "Miniature", FORM),
    ("en-passant", "En passant", FORM),
    ("time-trouble", "Time trouble", FORM),
)

#: NAGs that name a theme rather than grade a move. The graded advantage NAGs
#: ($14–$21) are left out on purpose: "White is slightly better" is an
#: assessment of every position ever reached, not something to index.
_NAG_THEMES: dict[int, str] = {}


def _map_nags(theme: str, *codes: int) -> None:
    for code in codes:
        _NAG_THEMES[code] = theme


_map_nags("zugzwang", 22, 23)
_map_nags("space", 26, 27, 28, 29)
_map_nags("development", 32, 33, 34, 35)
_map_nags("initiative", 36, 37, 38, 39)
_map_nags("attack", 40, 41)
_map_nags("compensation", 44, 45, 46, 47)
_map_nags("back-rank-weakness", 66, 67)
_map_nags("weak-king", 70, 71, 74, 75)
_map_nags("weak-pawns", 78, 79, 80, 81)
_map_nags("counterplay", 132, 133, 134, 135)
_map_nags("time-trouble", 136, 137, 138, 139)
_map_nags("novelty", 146)


@dataclass(frozen=True)
class ThemeTag:
    """One theme found in one game."""

    theme: str
    #: ``manual`` (a tag or marker the author wrote), ``nag`` (an annotation
    #: symbol), or ``derived`` (proved by the position).
    origin: str = "manual"
    #: Where in the game, or 0 for a theme attached to the whole game.
    ply: int = 0

    @property
    def name(self) -> str:
        return theme_name(self.theme)

    @property
    def category(self) -> str:
        entry = THEMES.get(self.theme)
        return entry.category if entry else TACTICAL

    @property
    def move_number(self) -> int:
        return (self.ply + 1) // 2

    def to_dict(self) -> dict:
        return {"theme": self.theme, "origin": self.origin, "ply": self.ply}

    @classmethod
    def from_dict(cls, data: dict) -> ThemeTag:
        return cls(
            theme=data.get("theme", ""),
            origin=data.get("origin", "manual"),
            ply=int(data.get("ply", 0)),
        )


def theme_name(identifier: str) -> str:
    """The display name of a theme, catalogued or not."""
    entry = THEMES.get(identifier)
    if entry:
        return entry.name
    words = identifier.replace("-", " ").replace("_", " ").strip()
    return words[:1].upper() + words[1:] if words else ""


def normalize(raw: str) -> str:
    """Fold an author's spelling onto a catalogue identifier.

    ``Back Rank Mate``, ``back_rank_mate`` and ``back-rank-mate`` are the same
    theme; anything unrecognised keeps its own slug rather than being discarded.
    """
    # Composed first: a decomposed accent is a combining mark, which \w skips.
    slug = unicodedata.normalize("NFC", raw or "").strip().lower()
    slug = re.sub(r"[\s_]+", "-", slug)
    slug = re.sub(r"[^\w-]", "", slug).strip("-")
    return _ALIASES.get(slug, slug)


_ALIASES = {
    "mate": "checkmate",
    "mate-in-one": "checkmate",
    "back-rank": "back-rank-mate",
    "smothered": "smothered-mate",
    "sac": "sacrifice",
    "queen-sacrifice": "sacrifice",
    "exchange-sacrifice": "sacrifice",
    "discovered-attack": "discovered-check",
    "opposite-coloured-bishops": "opposite-bishops",
    "opposite-color-bishops": "opposite-bishops",
    "opposite-side-castling": "opposite-castling",
    "ep": "en-passant",
    "zeitnot": "time-trouble",
}


def collect_themes(game: Game, *, derive: bool = True) -> list[ThemeTag]:
    """Every theme of *game*, deduplicated and in a stable order.

    Set ``derive=False`` to index only what a human marked, which is what an
    author who has curated their own themes will want.
    """
    found: dict[str, ThemeTag] = {}

    def record(theme: str, origin: str, ply: int = 0) -> None:
        if not theme:
            return
        existing = found.get(theme)
        # Manual marking outranks a NAG, which outranks a derivation: the
        # index should credit the author where the author spoke.
        if existing is None or _RANK[origin] < _RANK[existing.origin]:
            found[theme] = ThemeTag(theme, origin, ply)

    for raw in _tagged_themes(game):
        record(normalize(raw), "manual")

    for raw in _marked_themes(game.annotations):
        record(normalize(raw), "manual")

    for move, _depth in game.walk():
        marked = [*_marked_themes(move.annotations_before), *_marked_themes(move.annotations)]
        for raw in marked:
            record(normalize(raw), "manual", move.ply)
        for code in move.nags:
            theme = _NAG_THEMES.get(code)
            if theme:
                record(theme, "nag", move.ply)

    if derive:
        for theme, ply in _derived_themes(game):
            record(theme, "derived", ply)

    return sorted(found.values(), key=lambda tag: (tag.theme, tag.ply))


_RANK = {"manual": 0, "nag": 1, "derived": 2}


# --------------------------------------------------------------------------
# Author-supplied themes
# --------------------------------------------------------------------------


def _tagged_themes(game: Game):
    for tag in THEME_TAGS:
        yield from _split(game.headers.get(tag, ""))


def _marked_themes(annotations):
    for opcode in _THEME_MARKERS:
        yield from _split(annotations.extra.get(opcode, ""))


def _split(value: str):
    for part in re.split(r"[,;]", value or ""):
        part = part.strip()
        if part:
            yield part


# --------------------------------------------------------------------------
# Derived themes
# --------------------------------------------------------------------------


def _derived_themes(game: Game) -> list[tuple[str, int]]:
    """Themes the moves prove, with no evaluation involved."""
    found: list[tuple[str, int]] = []
    moves = game.moves
    if not moves:
        return found

    for index, move in enumerate(moves):
        san = move.san or ""
        if "=" in san:
            piece = san.split("=", 1)[1][:1].upper()
            found.append(("underpromotion" if piece in "RBN" else "promotion", move.ply))
        if "x" in san and _is_en_passant(moves, index, game):
            found.append(("en-passant", move.ply))
        if san.endswith("#"):
            found.extend(_mate_themes(move))
        elif "+" in san:
            found.extend(_check_themes(move))

    if _opposite_castling(moves):
        found.append(("opposite-castling", 0))
    if _is_stalemate(game):
        found.append(("stalemate", moves[-1].ply))
    if _is_miniature(game):
        found.append(("miniature", 0))

    ending = classify_endgame(game)
    if ending.reached and ending.opposite_bishops:
        found.append(("opposite-bishops", ending.ply))

    return found


def _board(fen: str) -> chess.Board | None:
    """A board from a FEN, or None when the FEN is unusable.

    A FEN that does not parse is a parser problem reported elsewhere; it must
    not take the theme index down with it.
    """
    if not fen:
        return None
    try:
        return chess.Board(fen)
    except ValueError:
        return None


def _mate_themes(move) -> list[tuple[str, int]]:
    found = [("checkmate", move.ply)]
    board = _board(move.fen_after)
    if board is None:
        return found

    checkers = board.checkers()
    if len(checkers) == 2:
        found.append(("double-check", move.ply))
    if _is_discovered(board, move, checkers):
        found.append(("discovered-check", move.ply))

    king = board.king(board.turn)
    if king is None:
        return found
    mating = list(checkers)
    if len(mating) == 1:
        piece = board.piece_at(mating[0])
        if piece and piece.piece_type == chess.KNIGHT and _is_smothered(board, king):
            found.append(("smothered-mate", move.ply))
        elif piece and piece.piece_type in (chess.ROOK, chess.QUEEN):
            home = 0 if board.turn == chess.WHITE else 7
            if chess.square_rank(king) == home and _is_back_rank(board, king):
                found.append(("back-rank-mate", move.ply))
    return found


def _check_themes(move) -> list[tuple[str, int]]:
    board = _board(move.fen_after)
    if board is None:
        return []
    checkers = board.checkers()
    found = []
    if len(checkers) == 2:
        found.append(("double-check", move.ply))
    if _is_discovered(board, move, checkers):
        found.append(("discovered-check", move.ply))
    return found


def _is_discovered(board: chess.Board, move, checkers) -> bool:
    """True when a checking piece is not the piece that just moved.

    A double check is discovered by definition; a single check is discovered
    when the checker sits somewhere other than the square the move landed on.
    """
    if not checkers:
        return False
    if not move.uci or len(move.uci) < 4:
        return False
    try:
        landed = chess.parse_square(move.uci[2:4])
    except ValueError:
        return False
    if (move.san or "").startswith("O-O"):
        # Castling moves two pieces, and the one that checks is the rook.
        rook_file = 3 if move.san.startswith("O-O-O") else 5
        landed = chess.square(rook_file, chess.square_rank(landed))
    return any(square != landed for square in checkers)


def _is_smothered(board: chess.Board, king: int) -> bool:
    """Every square around the mated king occupied by its own men."""
    colour = board.turn
    for square in chess.SquareSet(chess.BB_KING_ATTACKS[king]):
        piece = board.piece_at(square)
        if piece is None or piece.color != colour:
            return False
    return True


def _is_back_rank(board: chess.Board, king: int) -> bool:
    """The mated king is walled in by its own pawns on the rank in front.

    Without this test every rook mate on the first rank counts, including the
    ones where the king simply had nowhere to go on an empty board — which is
    technique, not the back-rank motif a reader is looking for.
    """
    colour = board.turn
    step = 8 if colour == chess.WHITE else -8
    file_index = chess.square_file(king)
    blocked = 0
    escapes = 0
    for offset in (-1, 0, 1):
        neighbour_file = file_index + offset
        if not 0 <= neighbour_file <= 7:
            continue
        square = king + step + offset
        if not 0 <= square <= 63:
            continue
        escapes += 1
        piece = board.piece_at(square)
        if piece is not None and piece.color == colour:
            blocked += 1
    return escapes > 0 and blocked == escapes


def _is_en_passant(moves, index: int, game: Game) -> bool:
    """A pawn capture onto a square that was empty before the move."""
    move = moves[index]
    san = move.san or ""
    if not san[:1].islower() or "x" not in san:
        return False  # only a pawn's SAN starts with a file letter
    before = moves[index - 1].fen_after if index else (game.start_fen or chess.STARTING_FEN)
    board = _board(before)
    if board is None or not move.uci or len(move.uci) < 4:
        return False
    try:
        target = chess.parse_square(move.uci[2:4])
    except ValueError:
        return False
    return board.piece_at(target) is None


def _opposite_castling(moves) -> bool:
    """One side castled short, the other long."""
    sides: dict[bool, str] = {}
    for move in moves:
        san = (move.san or "").rstrip("+#")
        if san in ("O-O", "O-O-O"):
            sides.setdefault(move.is_white, san)
    return len(sides) == 2 and len(set(sides.values())) == 2


def _is_stalemate(game: Game) -> bool:
    if game.result != "1/2-1/2" or not game.moves:
        return False
    board = _board(game.moves[-1].fen_after)
    return board is not None and board.is_stalemate()


def _is_miniature(game: Game) -> bool:
    """A short, decisive game — the traditional brilliancies chapter.

    A draw agreed in twenty moves is not a miniature, so the result has to be
    decisive, and a game starting from a set-up position has no move count to
    speak of.
    """
    if game.is_from_position or game.result not in ("1-0", "0-1"):
        return False
    return 0 < game.ply_count <= MINIATURE_MOVES * 2
