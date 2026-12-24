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

import math
import re
from dataclasses import dataclass, field
from typing import Any

from sigil_chess.core.game import Game, Move
from sigil_chess.engine.uci import MATE_VALUE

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

#: The constant in Lichess's centipawn-to-win-percentage curve. Kept as the
#: published value rather than refitted here: an annotation tool that agrees
#: with the tool authors already use is worth more than one that is 2% better
#: against some corpus and disagrees with everything.
_WIN_CURVE = 0.00368208

#: Position assessments, White's point of view: the NAG for a score at or above
#: each bound. See chessbook/SPEC.md section 3.4.
_POSITION_NAGS: tuple[tuple[int, int, int], ...] = (
    #  bound_cp, white-better NAG, black-better NAG
    (25, 10, 10),     # =    equal
    (80, 14, 15),     # ⩲ ⩱  slightly better
    (200, 16, 17),    # ± ∓  better
    (MATE_VALUE, 18, 19),  # +− −+  winning
)

#: What the author may already have said about a position, and the score band
#: each claim covers. Used to catch an assessment the engine flatly denies.
_NAG_CLAIM_BANDS: dict[int, tuple[float, float]] = {
    10: (-60, 60),                    # =
    11: (-60, 60),                    # = (quiet position)
    13: (-120, 120),                  # ∞ unclear
    14: (10, 150),                    # ⩲
    15: (-150, -10),                  # ⩱
    16: (60, 400),                    # ±
    17: (-400, -60),                  # ∓
    18: (250, float("inf")),          # +−
    19: (float("-inf"), -250),        # −+
}

_MATE_CLAIM_RE = re.compile(
    r"\b(?:mate|mates|mat|matt|xeque[- ]mate|checkmate)\b", re.IGNORECASE
)


def win_percent(value_cp: float) -> float:
    """Expected score for White, 0–100, from a centipawn evaluation."""
    if value_cp >= MATE_VALUE - 1000:
        return 100.0
    if value_cp <= -(MATE_VALUE - 1000):
        return 0.0
    return 50.0 + 50.0 * (2.0 / (1.0 + math.exp(-_WIN_CURVE * value_cp)) - 1.0)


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
        defaults = cls()
        return cls(
            inaccuracy=float(data.get("inaccuracy", defaults.inaccuracy)),
            mistake=float(data.get("mistake", defaults.mistake)),
            blunder=float(data.get("blunder", defaults.blunder)),
            only_move_gap=float(data.get("only_move_gap", defaults.only_move_gap)),
            diagram_swing=float(data.get("diagram_swing", defaults.diagram_swing)),
            assessment_slack=float(data.get("assessment_slack", defaults.assessment_slack)),
        )


# --------------------------------------------------------------------------
# Planning: which positions have to be looked at
# --------------------------------------------------------------------------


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


_START_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"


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
    plan = Plan()
    seen: set[str] = set()

    def position(fen: str) -> None:
        if fen and fen not in seen:
            seen.add(fen)
            plan.positions.append(fen)

    def walk(line: list[Move], prefix: list[int], start_fen: str, depth: int) -> None:
        current = start_fen
        for index, move in enumerate(line):
            path = [*prefix, index]
            after = move.fen_after
            if not after or not current:
                # A game assembled by hand may not carry positions. Nothing can
                # be judged without them, and inventing them here would mean a
                # second move generator beside the one in core.
                current = after
                continue

            if include_variations and depth < max_depth:
                for variation_index, variation in enumerate(move.variations):
                    walk(variation, [*path, variation_index], current, depth + 1)

            position(current)
            position(after)
            plan.moves.append(
                PlannedMove(
                    path=path,
                    ply=move.ply,
                    san=move.san,
                    uci=move.uci,
                    fen_before=current,
                    fen_after=after,
                    side="w" if move.is_white else "b",
                    depth=depth,
                    nags=list(move.nags),
                    comment=move.comment_after or move.comment_before,
                )
            )
            current = after

    walk(game.moves, [], game.start_fen or _START_FEN, 0)

    if max_moves > 0 and len(plan.moves) > max_moves:
        plan.moves = plan.moves[:max_moves]
        wanted = {fen for m in plan.moves for fen in (m.fen_before, m.fen_after)}
        plan.positions = [fen for fen in plan.positions if fen in wanted]
    return plan


# --------------------------------------------------------------------------
# Assessing: what the evaluations say about each move
# --------------------------------------------------------------------------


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


def _value(evaluation: dict[str, Any] | None) -> float | None:
    if not evaluation or not evaluation.get("ok", True):
        return None
    score = evaluation.get("score")
    if not isinstance(score, dict):
        return None
    value = score.get("value")
    return None if value is None else float(value)


def _position_nag(value_cp: float) -> int:
    for bound, white_nag, black_nag in _POSITION_NAGS:
        if abs(value_cp) < bound:
            return white_nag if value_cp >= 0 else black_nag
    return 18 if value_cp >= 0 else 19


def assess(
    plan: Plan,
    evaluations: dict[str, dict[str, Any]],
    thresholds: Thresholds | None = None,
) -> list[Assessment]:
    """Judge every planned move for which both positions were evaluated."""
    limits = thresholds or Thresholds()
    results: list[Assessment] = []

    for planned in plan.moves:
        before = evaluations.get(planned.fen_before)
        after = evaluations.get(planned.fen_after)
        value_before = _value(before)
        value_after = _value(after)
        if value_before is None or value_after is None:
            continue
        results.append(
            _assess_move(planned, before, after, value_before, value_after, limits)
        )

    return results


def _assess_move(
    planned: PlannedMove,
    before: dict[str, Any],
    after: dict[str, Any],
    value_before: float,
    value_after: float,
    limits: Thresholds,
) -> Assessment:
    """Judge one move from the positions on either side of it."""
    sign = 1.0 if planned.side == "w" else -1.0
    loss = (win_percent(value_before) - win_percent(value_after)) * sign
    loss_cp = (value_before - value_after) * sign

    assessment = Assessment(
        path=list(planned.path),
        ply=planned.ply,
        san=planned.san,
        side=planned.side,
        depth=planned.depth,
        fen_before=planned.fen_before,
        fen_after=planned.fen_after,
        score_before=dict(before.get("score") or {}),
        score_after=dict(after.get("score") or {}),
        loss=max(0.0, loss),
        loss_cp=round(max(0.0, min(loss_cp, 2 * MATE_VALUE))),
    )

    lines = before.get("lines") or []
    _record_best(assessment, planned, before, lines)
    _grade(assessment, limits)

    assessment.only_move = _is_only_move(lines, planned.side, limits)
    if (
        assessment.only_move
        and assessment.played_best
        and assessment.suggested_move_nag is None
    ):
        assessment.suggested_move_nag = 1     # !

    assessment.missed_mate = _missed_mate(assessment)
    assessment.suggested_position_nag = _position_nag(value_after)
    assessment.band_changed = (
        _position_nag(value_before) != assessment.suggested_position_nag
    )
    assessment.suggested_nags = _merge_nags(planned.nags, assessment)
    return assessment


def _record_best(
    assessment: Assessment,
    planned: PlannedMove,
    before: dict[str, Any],
    lines: list[dict[str, Any]],
) -> None:
    """What the engine would have played instead."""
    assessment.best_uci = str(before.get("best_uci") or "")
    assessment.best_san = str(before.get("best_san") or "")
    if lines:
        assessment.best_line = list(lines[0].get("pv_san") or [])[:8]
    assessment.played_best = bool(
        planned.uci and assessment.best_uci and planned.uci == assessment.best_uci
    )


def _grade(assessment: Assessment, limits: Thresholds) -> None:
    """The category, and the move symbol that goes with an error."""
    for threshold, category, nag in (
        (limits.blunder, "blunder", 4),            # ??
        (limits.mistake, "mistake", 2),            # ?
        (limits.inaccuracy, "inaccuracy", 6),      # ?!
    ):
        if assessment.loss >= threshold:
            assessment.category = category
            assessment.suggested_move_nag = nag
            return
    assessment.category = "best" if assessment.played_best else "good"


def _missed_mate(assessment: Assessment) -> bool:
    """A mate the mover had and did not keep or deliver.

    Win percentage cannot see this: mate in three and +9 are both 100%, and an
    author annotating a game says so anyway.
    """
    sign = 1 if assessment.side == "w" else -1
    mate_before = assessment.score_before.get("mate")
    if mate_before is None or mate_before * sign <= 0:
        return False
    # Checkmate on the board is "mate in 0", which has no sign; the value does.
    if assessment.score_after.get("value") == sign * MATE_VALUE:
        return False
    mate_after = assessment.score_after.get("mate")
    return mate_after is None or mate_after * sign <= 0


def _merge_nags(existing: list[int], assessment: Assessment) -> list[int]:
    """The author's NAGs with this run's assessments substituted in.

    Empty when the run has nothing to offer. Otherwise a symbol of the
    author's is replaced only by one of the same kind: a run with no opinion
    about the move leaves their ``!?`` where it was. Everything else they
    wrote — ``N`` for a novelty, ``∆`` for an idea — always survives.
    """
    from sigil_chess.core.nag import is_move_assessment, is_position_assessment

    move = assessment.suggested_move_nag
    position = (
        assessment.suggested_position_nag
        if assessment.band_changed or move is not None
        else None
    )
    if move is None and position is None:
        return []

    merged = [
        code for code in existing
        if not (move is not None and is_move_assessment(code))
        and not (position is not None and is_position_assessment(code))
    ]
    merged += [code for code in (move, position) if code is not None]

    # Ordered, so the same judgement always produces the same list and a book
    # rebuilt twice does not diff.
    return sorted(set(merged))


def _is_only_move(lines: list[dict[str, Any]], side: str, limits: Thresholds) -> bool:
    """True when every alternative the engine saw is much worse."""
    if len(lines) < 2:
        return False
    sign = 1.0 if side == "w" else -1.0
    best = _line_value(lines[0])
    second = _line_value(lines[1])
    if best is None or second is None:
        return False
    gap = (win_percent(best) - win_percent(second)) * sign
    return gap >= limits.only_move_gap


def _line_value(line: dict[str, Any]) -> float | None:
    score = line.get("score")
    if not isinstance(score, dict):
        return None
    value = score.get("value")
    return None if value is None else float(value)


# --------------------------------------------------------------------------
# Reviewing: what is worth telling the author
# --------------------------------------------------------------------------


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
    limits = thresholds or Thresholds()
    assessments = assess(plan, evaluations, limits)
    by_path = {tuple(a.path): a for a in assessments}

    findings: list[Finding] = []
    findings += check_announced_mates(game)
    findings += _assessment_conflicts(plan, evaluations, limits)
    findings += _missed_mates(assessments, plan)
    findings += _unsound_variations(plan, evaluations, limits)

    return GameReview(
        assessments=assessments,
        findings=findings,
        diagrams=_diagram_candidates(plan, by_path, limits, max_diagrams),
        summary=_summarise(assessments),
    )


def _missed_mates(assessments: list[Assessment], plan: Plan) -> list[Finding]:
    fen_by_path = {tuple(m.path): m.fen_before for m in plan.moves}
    findings = []
    for assessment in assessments:
        if not assessment.missed_mate:
            continue
        findings.append(
            Finding(
                code="missed_mate",
                severity="info",
                message=(
                    f"{assessment.san}: mate was available "
                    f"({assessment.best_san or 'see engine line'})."
                ),
                path=list(assessment.path),
                ply=assessment.ply,
                fen=fen_by_path.get(tuple(assessment.path), ""),
            )
        )
    return findings


def _assessment_conflicts(
    plan: Plan, evaluations: dict[str, dict[str, Any]], limits: Thresholds
) -> list[Finding]:
    """Where the author's symbol and the engine's number cannot both be right.

    Only claims the author actually made are checked. Inventing a disagreement
    for every unannotated move would bury the handful that matter, and an
    unannotated move makes no claim to disagree with.
    """
    findings: list[Finding] = []
    for planned in plan.moves:
        claims = [n for n in planned.nags if n in _NAG_CLAIM_BANDS]
        if not claims:
            continue
        value = _value(evaluations.get(planned.fen_after))
        if value is None:
            continue

        for claim in claims:
            low, high = _NAG_CLAIM_BANDS[claim]
            if low - limits.assessment_slack <= value <= high + limits.assessment_slack:
                continue
            findings.append(
                Finding(
                    code="assessment_disagrees",
                    severity="warning",
                    message=(
                        f"After {planned.san} the book gives "
                        f"{_nag_symbol(claim)} and the engine gives "
                        f"{_engine_text(evaluations.get(planned.fen_after))}."
                    ),
                    path=list(planned.path),
                    ply=planned.ply,
                    fen=planned.fen_after,
                )
            )
    return findings


def _unsound_variations(
    plan: Plan, evaluations: dict[str, dict[str, Any]], limits: Thresholds
) -> list[Finding]:
    """Variations that end worse than where they started, for their own side.

    A variation exists to show something. When the side that chose to enter it
    is materially worse at the end than at the branch point, and the author did
    not say so with a symbol, either the line is refuted or a move in it is
    mistyped — and both are worth a look before the book goes out.
    """
    findings: list[Finding] = []
    lines: dict[tuple[int, ...], list[PlannedMove]] = {}
    for planned in plan.moves:
        if planned.depth == 0:
            continue
        lines.setdefault(tuple(planned.path[:-1]), []).append(planned)

    for _, moves in lines.items():
        moves.sort(key=lambda m: m.path[-1])
        first, last = moves[0], moves[-1]
        start = _value(evaluations.get(first.fen_before))
        end = _value(evaluations.get(last.fen_after))
        if start is None or end is None:
            continue

        # The side that chose the line is the one to move at the branch point.
        sign = 1.0 if first.side == "w" else -1.0
        drop = (win_percent(start) - win_percent(end)) * sign
        if drop < limits.blunder:
            continue
        # An author who wrote ± or −+ at the end of the line already said this.
        if any(n in _NAG_CLAIM_BANDS for move in moves for n in move.nags):
            continue

        findings.append(
            Finding(
                code="variation_refuted",
                severity="warning",
                message=(
                    f"The line from {first.san} ends {drop:.0f} points worse for "
                    f"{'White' if first.side == 'w' else 'Black'} than the position "
                    "it branches from, and carries no assessment saying so."
                ),
                path=list(last.path),
                ply=last.ply,
                fen=last.fen_after,
            )
        )
    return findings


def check_announced_mates(game: Game) -> list[Finding]:
    """Moves written with ``#`` that do not mate, and prose that says they do.

    This needs no engine and runs whether or not one is installed. It is here
    rather than in the book validator because it is the same question the
    engine phase answers — is the claim true — and an author reads the answers
    together.
    """
    import chess

    findings: list[Finding] = []

    def walk(line: list[Move], prefix: list[int], start_fen: str) -> None:
        current = start_fen
        for index, move in enumerate(line):
            path = [*prefix, index]
            for variation_index, variation in enumerate(move.variations):
                walk(variation, [*path, variation_index], current)

            after = move.fen_after
            if after:
                try:
                    board = chess.Board(after)
                except ValueError:
                    current = after
                    continue

                claims_mate = move.san.endswith("#")
                is_mate = board.is_checkmate()
                if claims_mate and not is_mate:
                    findings.append(
                        Finding(
                            code="not_mate",
                            severity="error",
                            message=f"{move.san} is written as mate and is not mate.",
                            path=path, ply=move.ply, fen=after,
                        )
                    )
                elif is_mate and not claims_mate:
                    findings.append(
                        Finding(
                            code="unmarked_mate",
                            severity="info",
                            message=f"{move.san} is mate and is not written with '#'.",
                            path=path, ply=move.ply, fen=after,
                        )
                    )

                # A comment that announces mate on a move that ends the line
                # without mating: the classic "and mates in three" that does not.
                comment = move.comment_after or ""
                if (
                    _MATE_CLAIM_RE.search(comment)
                    and index == len(line) - 1
                    and not is_mate
                    and not board.is_game_over()
                ):
                    findings.append(
                        Finding(
                            code="mate_claimed_in_comment",
                            severity="warning",
                            message=(
                                f"The note after {move.san} announces mate and the "
                                "line stops before one."
                            ),
                            path=path, ply=move.ply, fen=after,
                        )
                    )
                current = after

    walk(game.moves, [], game.start_fen or _START_FEN)
    return findings


def _diagram_candidates(
    plan: Plan,
    by_path: dict[tuple[int, ...], Assessment],
    limits: Thresholds,
    maximum: int,
) -> list[DiagramCandidate]:
    """Positions where the game turned. Ranked, main line only.

    A diagram in the middle of a sub-variation is not what a reader wants, and
    a book that put one there would look like it was generated. Only the main
    line is offered.
    """
    candidates: list[DiagramCandidate] = []
    for planned in plan.moves:
        if planned.depth != 0:
            continue
        assessment = by_path.get(tuple(planned.path))
        if assessment is None:
            continue

        # A missed mate is worth a diagram whatever the swing says: win
        # percentage cannot distinguish mate in three from a winning endgame,
        # and the reader can.
        if assessment.missed_mate:
            reason = f"mate was missed at {planned.san}"
            priority = 0
        elif (
            assessment.category in ("blunder", "mistake")
            and assessment.loss >= limits.diagram_swing
        ):
            reason = f"the game turned on {planned.san}"
            priority = 1
        elif assessment.only_move and assessment.played_best:
            reason = f"{planned.san} was the only move"
            priority = 2
        else:
            continue

        candidates.append(
            DiagramCandidate(
                path=list(planned.path),
                ply=planned.ply,
                # The position *before* the move: the diagram a book prints
                # asks the reader to find what the player missed.
                fen=planned.fen_before,
                swing=assessment.loss,
                reason=reason,
                priority=priority,
            )
        )

    candidates.sort(key=lambda c: (c.priority, -c.swing, c.ply))
    return candidates[:maximum]


def _summarise(assessments: list[Assessment]) -> dict[str, Any]:
    summary: dict[str, Any] = {"moves": len(assessments)}
    for side in ("w", "b"):
        theirs = [a for a in assessments if a.side == side and a.depth == 0]
        counts = {
            key: sum(1 for a in theirs if a.category == key)
            for key in ("best", "good", "inaccuracy", "mistake", "blunder")
        }
        counts["moves"] = len(theirs)
        counts["average_loss"] = (
            round(sum(a.loss for a in theirs) / len(theirs), 2) if theirs else 0.0
        )
        summary["white" if side == "w" else "black"] = counts
    return summary


def _nag_symbol(code: int) -> str:
    from sigil_chess.core.nag import symbol

    return symbol(code) or f"${code}"


def _engine_text(evaluation: dict[str, Any] | None) -> str:
    score = (evaluation or {}).get("score") or {}
    return str(score.get("text") or "?")
