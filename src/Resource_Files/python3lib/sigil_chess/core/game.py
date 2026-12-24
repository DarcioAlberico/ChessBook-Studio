"""The game model.

Everything downstream — the layout engine, the move list widget, the validator —
reads this model rather than PGN text. It is deliberately a plain tree of
dataclasses: no chess logic, no rendering, no I/O. That keeps it cheap to
serialize across the C++ bridge and cheap to reason about.

Design notes
------------
Moves are stored in English SAN. Notation language is a *presentation* choice
applied at layout time (see :mod:`sigil_chess.core.san`), so the same game can
be typeset as ``Nf3`` or ``Cf3`` without touching the model.

Every move carries ``fen_after``. That is redundant with the move list, and it
is what makes the editor work: the XHTML the book ships records ``data-fen`` per
move, so a book can be read back into a model without replaying anything.

Variations are lists of move lists, hanging off the move they replace. A
variation's first move is an alternative to *that* move, not to the one after.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from collections.abc import Iterator
from dataclasses import dataclass, field
from typing import Any

__all__ = [
    "SEVEN_TAG_ROSTER",
    "DiagramRequest",
    "Game",
    "Move",
    "MoveAnnotations",
    "SourceRef",
]

#: The tags PGN requires, in the order they must be written.
SEVEN_TAG_ROSTER = ("Event", "Site", "Date", "Round", "White", "Black", "Result")


@dataclass
class SourceRef:
    """Where a game came from, so a problem can be traced back to its line."""

    path: str = ""
    game_index: int = 0
    line_number: int = 0

    def to_dict(self) -> dict[str, Any]:
        return {
            "path": self.path,
            "game_index": self.game_index,
            "line_number": self.line_number,
        }

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> SourceRef:
        return cls(
            path=data.get("path", ""),
            game_index=int(data.get("game_index", 0)),
            line_number=int(data.get("line_number", 0)),
        )


@dataclass
class DiagramRequest:
    """A request to typeset a diagram at this point in the game.

    ``origin`` records who asked, which decides what happens on a rebuild:
    ``pgn`` came from a ``{[#]}`` marker in the source and is regenerated,
    ``manual`` was placed by the author and must survive, ``auto`` came from a
    spacing rule and may be moved.
    """

    origin: str = "pgn"
    caption: str = ""
    orientation: str = ""
    options: dict[str, Any] = field(default_factory=dict)

    def to_dict(self) -> dict[str, Any]:
        return {
            "origin": self.origin,
            "caption": self.caption,
            "orientation": self.orientation,
            "options": dict(self.options),
        }

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> DiagramRequest:
        return cls(
            origin=data.get("origin", "pgn"),
            caption=data.get("caption", ""),
            orientation=data.get("orientation", ""),
            options=dict(data.get("options") or {}),
        )


@dataclass
class MoveAnnotations:
    """Machine-readable extras carried in PGN comments.

    These are the ``[%...]`` markers ChessBase, Lichess and Chess.com write.
    They are parsed out of the comment so the visible prose stays clean, and
    kept here so an export can put them back.
    """

    emt: str = ""
    clock: str = ""
    evaluation: str = ""
    arrows: list[str] = field(default_factory=list)
    highlights: list[str] = field(default_factory=list)
    extra: dict[str, str] = field(default_factory=dict)

    @property
    def is_empty(self) -> bool:
        return not (
            self.emt
            or self.clock
            or self.evaluation
            or self.arrows
            or self.highlights
            or self.extra
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "emt": self.emt,
            "clock": self.clock,
            "evaluation": self.evaluation,
            "arrows": list(self.arrows),
            "highlights": list(self.highlights),
            "extra": dict(self.extra),
        }

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> MoveAnnotations:
        return cls(
            emt=data.get("emt", ""),
            clock=data.get("clock", ""),
            evaluation=data.get("evaluation", ""),
            arrows=list(data.get("arrows") or []),
            highlights=list(data.get("highlights") or []),
            extra=dict(data.get("extra") or {}),
        )


@dataclass
class Move:
    """One move, plus everything a book prints around it."""

    san: str
    uci: str = ""
    fen_after: str = ""
    ply: int = 0
    nags: list[int] = field(default_factory=list)
    comment_before: str = ""
    comment_after: str = ""
    variations: list[list[Move]] = field(default_factory=list)
    diagram: DiagramRequest | None = None
    annotations: MoveAnnotations = field(default_factory=MoveAnnotations)
    #: The same two things for ``comment_before``, which the opening move of a
    #: variation carries: a ``{[#]}`` there asks for the position *before* it.
    diagram_before: bool = False
    annotations_before: MoveAnnotations = field(default_factory=MoveAnnotations)

    @property
    def move_number(self) -> int:
        """The number a book prints: ply 1 and 2 are both move 1."""
        return (self.ply + 1) // 2

    @property
    def is_white(self) -> bool:
        return self.ply % 2 == 1

    def number_prefix(self, *, force: bool = False) -> str:
        """The move number as a book sets it.

        White always gets ``12.``; Black gets ``12...`` only when something
        interrupted the flow — the start of a variation, or a comment or diagram
        between the two halves of the move. Callers pass ``force=True`` then.
        """
        if self.is_white:
            return f"{self.move_number}."
        return f"{self.move_number}..." if force else ""

    def to_dict(self) -> dict[str, Any]:
        payload: dict[str, Any] = {
            "san": self.san,
            "uci": self.uci,
            "fen_after": self.fen_after,
            "ply": self.ply,
        }
        # Omit empties so serialized games stay small and diff cleanly.
        if self.nags:
            payload["nags"] = list(self.nags)
        if self.comment_before:
            payload["comment_before"] = self.comment_before
        if self.comment_after:
            payload["comment_after"] = self.comment_after
        if self.variations:
            payload["variations"] = [
                [m.to_dict() for m in line] for line in self.variations
            ]
        if self.diagram is not None:
            payload["diagram"] = self.diagram.to_dict()
        if not self.annotations.is_empty:
            payload["annotations"] = self.annotations.to_dict()
        if self.diagram_before:
            payload["diagram_before"] = True
        if not self.annotations_before.is_empty:
            payload["annotations_before"] = self.annotations_before.to_dict()
        return payload

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> Move:
        return cls(
            san=data.get("san", ""),
            uci=data.get("uci", ""),
            fen_after=data.get("fen_after", ""),
            ply=int(data.get("ply", 0)),
            nags=list(data.get("nags") or []),
            comment_before=data.get("comment_before", ""),
            comment_after=data.get("comment_after", ""),
            variations=[
                [cls.from_dict(m) for m in line] for line in data.get("variations") or []
            ],
            diagram=(
                DiagramRequest.from_dict(data["diagram"])
                if data.get("diagram") is not None
                else None
            ),
            annotations=MoveAnnotations.from_dict(data.get("annotations") or {}),
            diagram_before=bool(data.get("diagram_before")),
            annotations_before=MoveAnnotations.from_dict(
                data.get("annotations_before") or {}
            ),
        )


@dataclass
class Game:
    """One game: headers, moves, and where it came from."""

    headers: dict[str, str] = field(default_factory=dict)
    moves: list[Move] = field(default_factory=list)
    start_fen: str | None = None
    result: str = "*"
    eco: str | None = None
    opening_name: str | None = None
    source: SourceRef = field(default_factory=SourceRef)
    comment_before: str = ""
    comment_after: str = ""

    #: The author asked for a diagram before the first move -- a ``{[#]}`` in
    #: the game's opening comment, which is how a book that starts from a
    #: position says "print this".
    #:
    #: It belongs to no move, so for a long time the parser noted the request,
    #: warned that it "will be placed at the starting position", and dropped
    #: it: the typesetter could only hang a diagram off a move. A real book
    #: turned up asking for it thirty times.
    start_diagram: bool = False

    #: Markers from the opening comment, ``comment_before``.
    annotations: MoveAnnotations = field(default_factory=MoveAnnotations)

    # -- Header conveniences ------------------------------------------------

    @property
    def white(self) -> str:
        return self.headers.get("White", "")

    @property
    def black(self) -> str:
        return self.headers.get("Black", "")

    @property
    def event(self) -> str:
        return self.headers.get("Event", "")

    @property
    def site(self) -> str:
        return self.headers.get("Site", "")

    @property
    def date(self) -> str:
        return self.headers.get("Date", "")

    @property
    def round(self) -> str:
        return self.headers.get("Round", "")

    @property
    def annotator(self) -> str:
        return self.headers.get("Annotator", "")

    def elo(self, colour: str) -> str:
        """The rating for ``"white"`` or ``"black"``, or an empty string.

        ``?`` and ``-`` are treated as absent, since PGN uses both as
        placeholders and a book must not print them.
        """
        raw = self.headers.get("WhiteElo" if colour == "white" else "BlackElo", "")
        return "" if raw.strip() in ("", "?", "-", "0") else raw.strip()

    @property
    def is_from_position(self) -> bool:
        """True when the game starts from a set-up position rather than move 1."""
        return self.start_fen is not None

    # -- Traversal ----------------------------------------------------------

    @property
    def ply_count(self) -> int:
        return len(self.moves)

    def walk(self) -> Iterator[tuple[Move, int]]:
        """Yield every move in the game with its variation depth.

        Depth 0 is the main line. Order is reading order: a move, then its
        variations, then the move after it — which is how a book sets them.
        """
        yield from _walk(self.moves, 0)

    def all_moves(self) -> list[Move]:
        return [move for move, _ in self.walk()]

    def find_diagrams(self) -> list[tuple[Move, DiagramRequest]]:
        """Every point where a diagram was requested, in reading order."""
        return [(m, m.diagram) for m, _ in self.walk() if m.diagram is not None]

    # -- Serialization ------------------------------------------------------

    def to_dict(self) -> dict[str, Any]:
        payload: dict[str, Any] = {
            "headers": dict(self.headers),
            "moves": [m.to_dict() for m in self.moves],
            "result": self.result,
            "source": self.source.to_dict(),
        }
        if self.start_fen:
            payload["start_fen"] = self.start_fen
        if self.eco:
            payload["eco"] = self.eco
        if self.opening_name:
            payload["opening_name"] = self.opening_name
        if self.comment_before:
            payload["comment_before"] = self.comment_before
        if self.comment_after:
            payload["comment_after"] = self.comment_after
        if self.start_diagram:
            payload["start_diagram"] = True
        if not self.annotations.is_empty:
            payload["annotations"] = self.annotations.to_dict()
        return payload

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> Game:
        return cls(
            headers=dict(data.get("headers") or {}),
            moves=[Move.from_dict(m) for m in data.get("moves") or []],
            start_fen=data.get("start_fen"),
            result=data.get("result", "*"),
            eco=data.get("eco"),
            opening_name=data.get("opening_name"),
            source=SourceRef.from_dict(data.get("source") or {}),
            comment_before=data.get("comment_before", ""),
            comment_after=data.get("comment_after", ""),
            start_diagram=bool(data.get("start_diagram")),
            annotations=MoveAnnotations.from_dict(data.get("annotations") or {}),
        )


def _walk(moves: list[Move], depth: int) -> Iterator[tuple[Move, int]]:
    for move in moves:
        yield move, depth
        for line in move.variations:
            yield from _walk(line, depth + 1)
