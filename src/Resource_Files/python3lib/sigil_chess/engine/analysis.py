"""Turning evaluations into things a book can print.

Everything here is pure. It takes a game and a table of evaluations — where
they came from is not its business — and returns assessments, suggested NAGs,
findings and diagram candidates. That is what makes the thresholds testable:
the suite checks that a queen given away is a blunder without ever starting a
process.

Why win percentage rather than centipawns
-----------------------------------------
The obvious rule — "losing more than three pawns of evaluation is a blunder" —
misjudges both ends of the scale. At +9 the difference between +9 and +5 is
nothing: both are winning, the author writes neither a ``?`` nor a ``??``, and
a book that printed one at every simplification would be unreadable. Near
equality the difference between +0.2 and -0.6 is the game, and three pawns
never sees it.

So the loss is measured in win percentage, on the logistic curve that maps
centipawns to expected result. It compresses the decided end and expands the
critical middle, which is what an annotator's judgement does. The centipawn
loss is reported alongside, because that is the number an author recognises.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, field, fields
from typing import Any

from sigil_chess._core import call
from sigil_chess.core.game import Game

__all__ = [
    "Assessment",
    "Finding",
    "GameReview",
    "Plan",
    "PlannedMove",
    "Thresholds",
    "assess",
    "plan_game",
    "review",
    "win_percent",
]


def win_percent(value_cp: float) -> float:
    """Expected score for White, 0–100, from a centipawn evaluation."""
    return call("engine.win_percent", {"value": value_cp})


@dataclass
class Thresholds:
    """Where one judgement stops and the next begins.

    All in win percentage lost by the player who moved, except where noted.
    The defaults are the ones annotation tools converged on; they are here as
    data because an opening survey and a beginners' book do not want the same
    sensitivity.
    """

    inaccuracy: float = 5.0
    mistake: float = 10.0
    blunder: float = 20.0

    #: A move is praised only when the alternatives are this much worse and
    #: there was a real choice. Suggesting ``!`` is editorial, so the bar is high.
    only_move_gap: float = 15.0

    #: Swing worth putting a diagram next to.
    diagram_swing: float = 12.0

    #: How far the engine has to be from an author's claimed assessment before
    #: it is worth saying so. In centipawns, outside the claim's own band.
    assessment_slack: float = 120.0

    @classmethod
    def from_dict(cls, data: dict[str, Any] | None) -> Thresholds:
        data = data or {}
        return cls(**{f.name: float(data.get(f.name, f.default)) for f in fields(cls)})


@dataclass
class PlannedMove:
    """One move to judge, and the two positions the judgement needs."""

    path: list[int]
    ply: int
    san: str
    uci: str
    fen_before: str
    fen_after: str
    side: str            #: ``w`` or ``b`` — who played it
    depth: int = 0       #: 0 is the main line, 1 a variation, 2 a sub-variation
    nags: list[int] = field(default_factory=list)
    comment: str = ""

    def to_dict(self) -> dict[str, Any]:
        return {
            "path": list(self.path),
            "ply": self.ply,
            "san": self.san,
            "uci": self.uci,
            "fen_before": self.fen_before,
            "fen_after": self.fen_after,
            "side": self.side,
            "depth": self.depth,
            "nags": list(self.nags),
            "comment": self.comment,
        }

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> PlannedMove:
        return cls(
            path=[int(p) for p in data.get("path") or []],
            ply=int(data.get("ply") or 0),
            san=str(data.get("san") or ""),
            uci=str(data.get("uci") or ""),
            fen_before=str(data.get("fen_before") or ""),
            fen_after=str(data.get("fen_after") or ""),
            side=str(data.get("side") or "w"),
            depth=int(data.get("depth") or 0),
            nags=[int(n) for n in data.get("nags") or []],
            comment=str(data.get("comment") or ""),
        )


@dataclass
class Plan:
    """The work an analysis run has to do."""

    moves: list[PlannedMove] = field(default_factory=list)
    #: Every distinct position, in the order they are first needed. This is the
    #: progress bar: two consecutive main-line moves share a position, so a
    #: forty-move game is eighty-one searches and not a hundred and sixty.
    positions: list[str] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return {
            "moves": [m.to_dict() for m in self.moves],
            "positions": list(self.positions),
        }

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> Plan:
        return cls(
            moves=[PlannedMove.from_dict(m) for m in data.get("moves") or []],
            positions=[str(p) for p in data.get("positions") or []],
        )


def plan_game(
    game: Game,
    *,
    include_variations: bool = True,
    max_depth: int = 2,
    max_moves: int = 0,
) -> Plan:
    """List the moves to judge and the positions that judging them needs.

    *max_depth* bounds how deep into sub-variations the run goes. A survey with
    six levels of analysis would otherwise turn a forty-move game into a
    thousand searches, and nobody annotates a sub-sub-variation with an engine
    before they have looked at the main line.
    """
    data = call(
        "engine.plan_game",
        {
            "game": game,
            "include_variations": include_variations,
            "max_depth": max_depth,
            "max_moves": max_moves,
        },
    )
    return Plan.from_dict(data)


@dataclass
class Assessment:
    """What the engine thinks of one move that was played."""

    path: list[int]
    ply: int
    san: str
    side: str
    depth: int

    #: The position the player had to solve, and the one they left. Carried on
    #: the assessment so the interface can put a row on the board without
    #: holding the plan open beside it.
    fen_before: str = ""
    fen_after: str = ""

    score_before: dict[str, Any] = field(default_factory=dict)
    score_after: dict[str, Any] = field(default_factory=dict)

    #: Win percentage the mover gave away. Never negative: an engine that likes
    #: the move more after searching the reply has not found an error.
    loss: float = 0.0
    #: The same in centipawns, for authors who think in pawns.
    loss_cp: int = 0

    #: ``best`` | ``good`` | ``inaccuracy`` | ``mistake`` | ``blunder``
    category: str = "good"

    best_san: str = ""
    best_uci: str = ""
    best_line: list[str] = field(default_factory=list)
    played_best: bool = False
    only_move: bool = False
    missed_mate: bool = False

    #: What to offer the author. Never applied automatically — chessbook
    #: ROADMAP.md Phase 6: "Sempre como sugestão revisável".
    suggested_move_nag: int | None = None
    #: What the engine says the position is now. Always filled in, because the
    #: reviewer wants to see it; only *offered* when it is news — see
    #: ``band_changed``.
    suggested_position_nag: int | None = None
    #: True when the position changed assessment band over this move. An
    #: opening survey where the engine says ⩲ for forty consecutive moves has
    #: one thing to say, not forty, and a tool that offered a symbol on every
    #: move would be turned off by the second game.
    band_changed: bool = False
    #: The complete replacement NAG set for this move, if the reviewer accepts:
    #: what the author already wrote, with the assessments this run supersedes
    #: taken out and the new ones put in. Composed here rather than in the
    #: interface so that "which NAGs are assessments" stays one table.
    suggested_nags: list[int] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return {
            "path": list(self.path),
            "ply": self.ply,
            "san": self.san,
            "side": self.side,
            "depth": self.depth,
            "fen_before": self.fen_before,
            "fen_after": self.fen_after,
            "score_before": dict(self.score_before),
            "score_after": dict(self.score_after),
            "loss": round(self.loss, 2),
            "loss_cp": self.loss_cp,
            "category": self.category,
            "best_san": self.best_san,
            "best_uci": self.best_uci,
            "best_line": list(self.best_line),
            "played_best": self.played_best,
            "only_move": self.only_move,
            "missed_mate": self.missed_mate,
            "suggested_move_nag": self.suggested_move_nag,
            "suggested_position_nag": self.suggested_position_nag,
            "band_changed": self.band_changed,
            "suggested_nags": list(self.suggested_nags),
        }


def assess(
    plan: Plan,
    evaluations: dict[str, dict[str, Any]],
    thresholds: Thresholds | None = None,
) -> list[Assessment]:
    """Judge every planned move for which both positions were evaluated."""
    data = call("engine.assess", _judging(plan, evaluations, thresholds))
    return [Assessment(**assessment) for assessment in data]


@dataclass
class Finding:
    """One thing the engine noticed that a reader would notice too."""

    code: str
    severity: str          #: ``error`` | ``warning`` | ``info``
    message: str
    path: list[int] = field(default_factory=list)
    ply: int = 0
    fen: str = ""

    def to_dict(self) -> dict[str, Any]:
        return {
            "code": self.code,
            "severity": self.severity,
            "message": self.message,
            "path": list(self.path),
            "ply": self.ply,
            "fen": self.fen,
        }


@dataclass
class DiagramCandidate:
    """A position the run thinks is worth printing."""

    path: list[int]
    ply: int
    fen: str
    swing: float
    reason: str
    #: Why it is on the list, as a rank. Swing alone is the wrong order: an
    #: only-move has, by definition, almost no swing, so ranking by swing puts
    #: every forced recapture above the move the game turned on.
    priority: int = 2

    def to_dict(self) -> dict[str, Any]:
        return {
            "path": list(self.path),
            "ply": self.ply,
            "fen": self.fen,
            "swing": round(self.swing, 2),
            "reason": self.reason,
            "priority": self.priority,
        }


@dataclass
class GameReview:
    """Everything one analysis run produced."""

    assessments: list[Assessment] = field(default_factory=list)
    findings: list[Finding] = field(default_factory=list)
    diagrams: list[DiagramCandidate] = field(default_factory=list)
    summary: dict[str, Any] = field(default_factory=dict)

    def to_dict(self) -> dict[str, Any]:
        return {
            "assessments": [a.to_dict() for a in self.assessments],
            "findings": [f.to_dict() for f in self.findings],
            "diagrams": [d.to_dict() for d in self.diagrams],
            "summary": dict(self.summary),
        }


def review(
    game: Game,
    plan: Plan,
    evaluations: dict[str, dict[str, Any]],
    thresholds: Thresholds | None = None,
    *,
    max_diagrams: int = 8,
) -> GameReview:
    """Assess every move, then say what is worth acting on."""
    data = call(
        "engine.review",
        {
            "game": game,
            "max_diagrams": max_diagrams,
            **_judging(plan, evaluations, thresholds),
        },
    )
    return GameReview(
        assessments=[Assessment(**assessment) for assessment in data["assessments"]],
        findings=[Finding(**finding) for finding in data["findings"]],
        diagrams=[DiagramCandidate(**diagram) for diagram in data["diagrams"]],
        summary=data["summary"],
    )


def check_announced_mates(game: Game) -> list[Finding]:
    """Moves written with ``#`` that do not mate, and prose that says they do.

    This needs no engine and runs whether or not one is installed. It is here
    rather than in the book validator because it is the same question the
    engine phase answers — is the claim true — and an author reads the answers
    together.
    """
    return [Finding(**finding) for finding in call("engine.announced_mates", {"game": game})]


def _judging(
    plan: Plan, evaluations: dict[str, dict[str, Any]], thresholds: Thresholds | None
) -> dict[str, Any]:
    return {
        "plan": plan,
        "evaluations": evaluations,
        "thresholds": asdict(thresholds or Thresholds()),
    }
