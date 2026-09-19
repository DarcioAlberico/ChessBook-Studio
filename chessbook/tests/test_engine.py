"""Phase 6 — the engine layer.

Two halves, tested differently.

The judgement half is pure: it takes evaluations and returns assessments, NAG
suggestions and findings. Those tests hand it the numbers directly, so a
threshold is checked against the number that produces it rather than against
whatever a search happened to return that day.

The talking half needs a process. It gets one — ``fake_engine.py``, a real UCI
engine that searches a single ply — so the handshake, the options, MultiPV and
the death of an engine mid-run are all exercised on a live pipe. A machine with
Stockfish installed runs one extra test against it; a machine without does not,
and the suite still covers everything that is this project's code.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

import chess
import chess.engine
import pytest

from sigil_chess import bridge
from sigil_chess.core.game import Game, Move
from sigil_chess.engine import analysis, discovery, uci

FAKE_ENGINE = str(Path(__file__).with_name("fake_engine.py"))


def fake_options(**overrides) -> uci.Options:
    """Options that start the test engine."""
    return uci.Options(path=sys.executable, args=[FAKE_ENGINE], **overrides)


@pytest.fixture(autouse=True)
def _no_leftover_engine():
    """No test inherits another's engine process."""
    uci.close_session()
    yield
    uci.close_session()


# --------------------------------------------------------------------------
# Scores
# --------------------------------------------------------------------------


def test_score_payload_is_white_relative():
    """Black to move, Black winning: the engine says +, the payload says −.

    This is the conversion every sign error in the module would have gone
    through, so it is the first thing pinned down.
    """
    black_to_move = chess.Board("7k/8/8/8/8/8/8/qqqK4 b - - 0 1")
    pov = chess.engine.PovScore(chess.engine.Cp(500), black_to_move.turn)
    payload = uci.score_payload(pov)
    assert payload["cp"] == -500
    assert payload["value"] == -500
    assert payload["text"] == "-5.00"


def test_score_payload_mate_outranks_material():
    pov = chess.engine.PovScore(chess.engine.Mate(3), chess.WHITE)
    payload = uci.score_payload(pov)
    assert payload["mate"] == 3
    assert payload["cp"] is None
    assert payload["value"] > 9000
    assert payload["text"] == "#3"


def test_faster_mate_scores_higher():
    quick = uci.score_payload(chess.engine.PovScore(chess.engine.Mate(1), chess.WHITE))
    slow = uci.score_payload(chess.engine.PovScore(chess.engine.Mate(8), chess.WHITE))
    assert quick["value"] > slow["value"]


def test_win_percent_is_monotonic_and_symmetric():
    assert analysis.win_percent(0) == pytest.approx(50.0)
    assert analysis.win_percent(300) > analysis.win_percent(100) > 50.0
    assert analysis.win_percent(-300) == pytest.approx(100 - analysis.win_percent(300))
    assert analysis.win_percent(uci.MATE_VALUE) == 100.0
    assert analysis.win_percent(-uci.MATE_VALUE) == 0.0


def test_win_percent_compresses_decided_positions():
    """The reason the thresholds are in win percentage and not centipawns.

    Three pawns thrown away at equality is the game; three pawns thrown away
    from +9 is nothing. A centipawn threshold cannot tell those apart, and an
    annotator does it without thinking.
    """
    at_equality = analysis.win_percent(0) - analysis.win_percent(-300)
    when_winning = analysis.win_percent(900) - analysis.win_percent(600)
    assert at_equality > 3 * when_winning


# --------------------------------------------------------------------------
# Planning
# --------------------------------------------------------------------------


def linear_game(sans: list[str], start_fen: str | None = None) -> Game:
    """Build a game by playing *sans*, filling in the positions as it goes."""
    board = chess.Board(start_fen) if start_fen else chess.Board()
    moves: list[Move] = []
    for index, san in enumerate(sans, start=1):
        move = board.parse_san(san)
        board.push(move)
        moves.append(Move(san=san, uci=move.uci(), fen_after=board.fen(), ply=index))
    return Game(moves=moves, start_fen=start_fen)


def test_plan_shares_the_position_between_consecutive_moves():
    """Eight moves need nine positions, not sixteen.

    This is the whole reason the plan is a position list rather than a move
    list: a run that searched every move's before and after separately would
    take twice as long for identical results.
    """
    game = linear_game(["e4", "e5", "Nf3", "Nc6", "Bb5", "a6", "Ba4", "Nf6"])
    plan = analysis.plan_game(game, include_variations=False)
    assert len(plan.moves) == 8
    assert len(plan.positions) == 9


def test_plan_walks_variations_from_the_branch_point():
    """A variation replaces the move it hangs on, so it starts before it."""
    game = linear_game(["e4", "e5", "Nf3"])
    board = chess.Board()
    board.push_san("e4")
    board.push_san("e5")
    alternative = board.copy()
    alternative.push_san("Bc4")
    game.moves[2].variations = [
        [Move(san="Bc4", uci="f1c4", fen_after=alternative.fen(), ply=3)]
    ]

    plan = analysis.plan_game(game)
    branch = next(m for m in plan.moves if m.san == "Bc4")
    mainline = next(m for m in plan.moves if m.san == "Nf3")
    assert branch.fen_before == mainline.fen_before
    assert branch.depth == 1
    assert branch.path == [2, 0, 0]


def test_plan_respects_max_depth():
    game = linear_game(["e4"])
    board = chess.Board()
    deep = board.copy()
    deep.push_san("d4")
    inner = deep.copy()
    inner.push_san("d5")
    game.moves[0].variations = [
        [Move(san="d4", uci="d2d4", fen_after=deep.fen(), ply=1,
              variations=[[Move(san="d5", uci="d7d5", fen_after=inner.fen(), ply=2)]])]
    ]

    shallow = analysis.plan_game(game, max_depth=1)
    assert [m.san for m in shallow.moves] == ["d4", "e4"]

    without = analysis.plan_game(game, include_variations=False)
    assert [m.san for m in without.moves] == ["e4"]


def test_plan_skips_moves_with_no_position():
    """A game assembled by hand may carry no FENs. Nothing is judged then.

    Filling them in here would mean a second move generator beside the one in
    core, and two generators disagree eventually.
    """
    game = Game(moves=[Move(san="e4", uci="e2e4", ply=1)])
    assert analysis.plan_game(game).moves == []


# --------------------------------------------------------------------------
# Assessment — the thresholds, checked against the numbers that produce them
# --------------------------------------------------------------------------


def evaluations_for(plan: analysis.Plan, values: dict[str, int]) -> dict:
    """Turn ``{fen: white-relative centipawns}`` into analysis replies."""
    return {
        fen: {
            "ok": True,
            "fen": fen,
            "score": {"cp": value, "mate": None, "value": value,
                      "text": f"{value / 100:+.2f}"},
            "lines": [{"multipv": 1, "score": {"value": value}, "pv_san": [], "pv_uci": []}],
            "best_uci": "",
            "best_san": "",
        }
        for fen, value in values.items()
    }


def two_move_plan(white_before: int, white_after: int) -> tuple[analysis.Plan, dict]:
    game = linear_game(["e4"])
    plan = analysis.plan_game(game, include_variations=False)
    before, after = plan.moves[0].fen_before, plan.moves[0].fen_after
    return plan, evaluations_for(plan, {before: white_before, after: white_after})


@pytest.mark.parametrize(
    ("before", "after", "category"),
    [
        (20, 10, "good"),          # nothing happened
        (20, -80, "inaccuracy"),   # a tempo
        (20, -180, "mistake"),     # a pawn and then some
        (20, -600, "blunder"),     # a piece
    ],
)
def test_categories_follow_the_win_percentage_lost(before, after, category):
    plan, evaluations = two_move_plan(before, after)
    result = analysis.assess(plan, evaluations)
    assert result[0].category == category


def test_a_loss_from_a_decided_position_is_not_a_blunder():
    """+9 down to +6 is not the error that +0 down to −3 is.

    A centipawn threshold reads a three-pawn drop the same wherever it happens
    and would call both a blunder. This is the case that rule gets wrong, so it
    has its own test. The move is still marked — six points of win percentage
    is a real if minor slip — but as an inaccuracy, not as the game.
    """
    plan, evaluations = two_move_plan(900, 600)
    assert analysis.assess(plan, evaluations)[0].category == "inaccuracy"


def test_the_same_drop_at_equality_is_a_blunder():
    plan, evaluations = two_move_plan(0, -300)
    assert analysis.assess(plan, evaluations)[0].category == "blunder"


def test_black_losing_ground_is_measured_from_black_side():
    """The sign test. White-relative scores rising is Black's error."""
    game = linear_game(["e4", "e5"])
    plan = analysis.plan_game(game, include_variations=False)
    black = plan.moves[1]
    evaluations = evaluations_for(
        plan,
        {plan.moves[0].fen_before: 20, black.fen_before: 20, black.fen_after: 600},
    )
    result = analysis.assess(plan, evaluations)
    assert result[1].side == "b"
    assert result[1].category == "blunder"
    assert result[1].loss > 20


def test_an_improved_evaluation_is_never_a_negative_loss():
    plan, evaluations = two_move_plan(0, 400)
    assessment = analysis.assess(plan, evaluations)[0]
    assert assessment.loss == 0.0
    assert assessment.loss_cp == 0


def test_thresholds_are_configurable():
    plan, evaluations = two_move_plan(20, -80)
    strict = analysis.Thresholds(inaccuracy=1.0, mistake=2.0, blunder=3.0)
    assert analysis.assess(plan, evaluations, strict)[0].category == "blunder"


def test_suggested_position_nag_tracks_the_evaluation():
    for value, expected in ((5, 10), (60, 14), (-60, 15), (150, 16), (-150, 17),
                            (500, 18), (-500, 19)):
        plan, evaluations = two_move_plan(0, value)
        assert analysis.assess(plan, evaluations)[0].suggested_position_nag == expected


def test_suggested_move_nags_are_the_ones_a_book_prints():
    for after, expected in ((-80, 6), (-180, 2), (-600, 4)):
        plan, evaluations = two_move_plan(20, after)
        assert analysis.assess(plan, evaluations)[0].suggested_move_nag == expected


def test_the_position_symbol_is_only_offered_when_it_is_news():
    """Forty moves of ⩲ is one thing to say, not forty.

    The band the position sits in is always reported -- the reviewer wants to
    see it -- but it only enters the replacement set when it changed or when
    the move itself is being marked.
    """
    plan, evaluations = two_move_plan(60, 65)     # ⩲ before and after
    quiet = analysis.assess(plan, evaluations)[0]
    assert quiet.suggested_position_nag == 14
    assert not quiet.band_changed
    assert quiet.suggested_nags == []

    plan, evaluations = two_move_plan(60, 300)    # ⩲ becomes +−
    news = analysis.assess(plan, evaluations)[0]
    assert news.band_changed
    assert news.suggested_nags == [18]


def test_merging_keeps_the_symbols_the_engine_has_no_opinion_about():
    """``N`` for a novelty is the author's and survives the engine's pass."""
    game = linear_game(["e4"])
    game.moves[0].nags = [146, 16]          # N, ±
    plan = analysis.plan_game(game, include_variations=False)
    evaluations = evaluations_for(
        plan, {plan.moves[0].fen_before: 0, plan.moves[0].fen_after: -600}
    )
    assessment = analysis.assess(plan, evaluations)[0]
    assert 146 in assessment.suggested_nags       # the novelty stayed
    assert 16 not in assessment.suggested_nags    # the stale assessment went
    assert 4 in assessment.suggested_nags         # ?? for the blunder
    assert 19 in assessment.suggested_nags        # −+ for where it left things


def test_a_good_move_gets_no_move_nag():
    plan, evaluations = two_move_plan(20, 10)
    assert analysis.assess(plan, evaluations)[0].suggested_move_nag is None


def test_only_move_needs_a_second_line_to_compare_against():
    """``!`` is editorial, so it is only offered when the engine can prove it."""
    game = linear_game(["e4"])
    plan = analysis.plan_game(game, include_variations=False)
    before, after = plan.moves[0].fen_before, plan.moves[0].fen_after
    evaluations = evaluations_for(plan, {before: 30, after: 30})
    evaluations[before]["best_uci"] = "e2e4"
    evaluations[before]["lines"] = [
        {"multipv": 1, "score": {"value": 30}, "pv_san": ["e4"], "pv_uci": ["e2e4"]},
        {"multipv": 2, "score": {"value": -500}, "pv_san": ["b4"], "pv_uci": ["b2b4"]},
    ]
    assessment = analysis.assess(plan, evaluations)[0]
    assert assessment.only_move
    assert assessment.played_best
    assert assessment.suggested_move_nag == 1


def test_a_single_line_never_claims_an_only_move():
    plan, evaluations = two_move_plan(30, 30)
    assert not analysis.assess(plan, evaluations)[0].only_move


def test_missed_mate_is_reported_even_when_still_winning():
    """Mate in three and +9 are both 100%, so the swing cannot see this."""
    game = linear_game(["e4"])
    plan = analysis.plan_game(game, include_variations=False)
    before, after = plan.moves[0].fen_before, plan.moves[0].fen_after
    evaluations = evaluations_for(plan, {before: 0, after: 900})
    evaluations[before]["score"] = {"cp": None, "mate": 3, "value": 9997, "text": "#3"}
    assessment = analysis.assess(plan, evaluations)[0]
    assert assessment.missed_mate
    assert assessment.category == "good"   # still winning; not an error to print


def test_keeping_the_mate_is_not_a_missed_mate():
    game = linear_game(["e4"])
    plan = analysis.plan_game(game, include_variations=False)
    before, after = plan.moves[0].fen_before, plan.moves[0].fen_after
    evaluations = evaluations_for(plan, {before: 0, after: 0})
    evaluations[before]["score"] = {"cp": None, "mate": 3, "value": 9997, "text": "#3"}
    evaluations[after]["score"] = {"cp": None, "mate": 2, "value": 9998, "text": "#2"}
    assert not analysis.assess(plan, evaluations)[0].missed_mate


def test_a_move_with_no_evaluation_is_not_judged():
    plan, _ = two_move_plan(0, 0)
    assert analysis.assess(plan, {}) == []


# --------------------------------------------------------------------------
# Review — findings and diagram candidates
# --------------------------------------------------------------------------


def test_announced_mate_that_is_not_mate_is_an_error():
    """No engine needed, and none is started: this is a rules question."""
    game = linear_game(["e4", "e5", "Qh5", "Nc6", "Bc4", "Nf6"])
    game.moves[-1].san = "Nf6#"
    findings = analysis.check_announced_mates(game)
    assert [f.code for f in findings] == ["not_mate"]
    assert findings[0].severity == "error"


def test_a_real_mate_written_without_the_hash_is_only_noted():
    game = linear_game(["e4", "e5", "Qh5", "Nc6", "Bc4", "Nf6", "Qxf7#"])
    game.moves[-1].san = "Qxf7"
    codes = [f.code for f in analysis.check_announced_mates(game)]
    assert codes == ["unmarked_mate"]
    assert analysis.check_announced_mates(linear_game(
        ["e4", "e5", "Qh5", "Nc6", "Bc4", "Nf6", "Qxf7#"])) == []


def test_a_note_announcing_mate_on_a_line_that_stops_short():
    game = linear_game(["e4", "e5", "Qh5"])
    game.moves[-1].comment_after = "and White mates in two"
    codes = [f.code for f in analysis.check_announced_mates(game)]
    assert "mate_claimed_in_comment" in codes


def test_an_assessment_the_engine_denies_is_a_warning():
    game = linear_game(["e4"])
    game.moves[0].nags = [18]           # +− : White is winning
    plan = analysis.plan_game(game, include_variations=False)
    evaluations = evaluations_for(
        plan, {plan.moves[0].fen_before: 0, plan.moves[0].fen_after: -400}
    )
    result = analysis.review(game, plan, evaluations)
    conflicts = [f for f in result.findings if f.code == "assessment_disagrees"]
    assert len(conflicts) == 1
    assert conflicts[0].severity == "warning"


def test_an_assessment_within_the_slack_is_left_alone():
    game = linear_game(["e4"])
    game.moves[0].nags = [14]           # ⩲ : slightly better for White
    plan = analysis.plan_game(game, include_variations=False)
    evaluations = evaluations_for(
        plan, {plan.moves[0].fen_before: 0, plan.moves[0].fen_after: 60}
    )
    result = analysis.review(game, plan, evaluations)
    assert [f for f in result.findings if f.code == "assessment_disagrees"] == []


def test_an_unannotated_move_makes_no_claim_to_disagree_with():
    """The rule that keeps this check from firing on every move in the book."""
    game = linear_game(["e4"])
    plan = analysis.plan_game(game, include_variations=False)
    evaluations = evaluations_for(
        plan, {plan.moves[0].fen_before: 0, plan.moves[0].fen_after: -900}
    )
    result = analysis.review(game, plan, evaluations)
    assert [f for f in result.findings if f.code == "assessment_disagrees"] == []


def test_a_variation_that_collapses_without_saying_so_is_flagged():
    game = linear_game(["e4", "e5", "Nf3"])
    board = chess.Board()
    board.push_san("e4")
    board.push_san("e5")
    branch = board.fen()
    alternative = board.copy()
    alternative.push_san("Qh5")
    game.moves[2].variations = [
        [Move(san="Qh5", uci="d1h5", fen_after=alternative.fen(), ply=3)]
    ]

    plan = analysis.plan_game(game)
    evaluations = evaluations_for(plan, dict.fromkeys(plan.positions, 0))
    evaluations[alternative.fen()] = evaluations_for(
        plan, {alternative.fen(): -700}
    )[alternative.fen()]
    assert branch in plan.positions

    result = analysis.review(game, plan, evaluations)
    assert [f.code for f in result.findings if f.code == "variation_refuted"]


def test_a_variation_the_author_already_assessed_is_left_alone():
    game = linear_game(["e4", "e5", "Nf3"])
    board = chess.Board()
    board.push_san("e4")
    board.push_san("e5")
    alternative = board.copy()
    alternative.push_san("Qh5")
    game.moves[2].variations = [
        [Move(san="Qh5", uci="d1h5", fen_after=alternative.fen(), ply=3, nags=[17])]
    ]

    plan = analysis.plan_game(game)
    evaluations = evaluations_for(plan, dict.fromkeys(plan.positions, 0))
    evaluations[alternative.fen()]["score"]["value"] = -700
    result = analysis.review(game, plan, evaluations)
    assert [f for f in result.findings if f.code == "variation_refuted"] == []


def test_diagram_candidates_are_the_positions_before_the_error():
    """A book prints the position the player had to solve, not the one after."""
    game = linear_game(["e4", "e5"])
    plan = analysis.plan_game(game, include_variations=False)
    evaluations = evaluations_for(
        plan,
        {
            plan.moves[0].fen_before: 20,
            plan.moves[0].fen_after: 20,
            plan.moves[1].fen_after: 800,
        },
    )
    result = analysis.review(game, plan, evaluations)
    assert result.diagrams
    assert result.diagrams[0].fen == plan.moves[1].fen_before
    assert result.diagrams[0].ply == 2


def test_the_move_the_game_turned_on_outranks_a_forced_recapture():
    """Swing alone is the wrong order, and a real game shows it.

    An only-move has, by definition, almost no swing -- the player found it.
    Ranking by swing put every forced recapture of a won ending above the move
    the game actually turned on, which is the opposite of what a book wants.
    """
    game = linear_game(["e4", "e5", "Nf3", "Nc6", "Bb5", "a6"])
    plan = analysis.plan_game(game, include_variations=False)
    evaluations = evaluations_for(plan, dict.fromkeys(plan.positions, 0))

    # Black's fourth move is the only move: the alternative loses a queen.
    only = plan.moves[3]
    evaluations[only.fen_before]["best_uci"] = only.uci
    evaluations[only.fen_before]["lines"] = [
        {"multipv": 1, "score": {"value": 0}, "pv_san": [], "pv_uci": [only.uci]},
        {"multipv": 2, "score": {"value": 900}, "pv_san": [], "pv_uci": ["a7a6"]},
    ]
    # Black's sixth throws the game away.
    evaluations[plan.moves[5].fen_after]["score"]["value"] = 800

    result = analysis.review(game, plan, evaluations)
    reasons = [c.reason for c in result.diagrams]
    assert "turned on" in reasons[0]
    assert any("only move" in reason for reason in reasons[1:])


def test_diagram_candidates_stay_out_of_variations():
    game = linear_game(["e4", "e5", "Nf3"])
    board = chess.Board()
    board.push_san("e4")
    board.push_san("e5")
    alternative = board.copy()
    alternative.push_san("Qh5")
    game.moves[2].variations = [
        [Move(san="Qh5", uci="d1h5", fen_after=alternative.fen(), ply=3)]
    ]
    plan = analysis.plan_game(game)
    evaluations = evaluations_for(plan, dict.fromkeys(plan.positions, 0))
    evaluations[alternative.fen()]["score"]["value"] = -900

    result = analysis.review(game, plan, evaluations)
    assert all(len(candidate.path) == 1 for candidate in result.diagrams)


def test_summary_counts_each_side_separately():
    game = linear_game(["e4", "e5", "Nf3", "Nc6"])
    plan = analysis.plan_game(game, include_variations=False)
    evaluations = evaluations_for(plan, dict.fromkeys(plan.positions, 0))
    # The *last* position, so the change belongs to one move. A position in the
    # middle is the "after" of one move and the "before" of the next, and
    # moving it would make both sides blunder -- which is the sharing the plan
    # exists to exploit, and a trap when writing a fixture.
    evaluations[plan.moves[3].fen_after]["score"]["value"] = 700   # Black blundered
    result = analysis.review(game, plan, evaluations)
    assert result.summary["black"]["blunder"] == 1
    assert result.summary["white"]["blunder"] == 0
    assert result.summary["white"]["moves"] == 2


# --------------------------------------------------------------------------
# The engine itself — a live process on a pipe
# --------------------------------------------------------------------------


def test_a_session_starts_and_identifies_itself():
    session = uci.session(fake_options())
    assert session.open()
    assert session.identity.get("name") == "FakeFish 1.0"
    assert "MultiPV" in session.available_options


def test_analysis_finds_the_free_queen():
    """One ply is enough for this, which is why the fake engine searches one."""
    session = uci.session(fake_options())
    # Black queen on d4, White rook on d1: taking it is the only sane move.
    result = session.analyse("4k3/8/8/8/3q4/8/8/3RK3 w - - 0 1",
                             uci.Limit(movetime_ms=10))
    assert result["ok"]
    assert result["best_uci"] == "d1d4"
    assert result["best_san"] == "Rxd4"
    assert result["score"]["value"] >= 500   # a rook up, White to move


def test_multipv_returns_ranked_alternatives():
    session = uci.session(fake_options(multipv=3))
    result = session.analyse("4k3/8/8/8/3q4/8/8/3RK3 w - - 0 1",
                             uci.Limit(movetime_ms=10), multipv=3)
    assert len(result["lines"]) == 3
    values = [line["score"]["value"] for line in result["lines"]]
    assert values == sorted(values, reverse=True)


def test_a_finished_game_is_answered_without_asking_the_engine():
    """An engine told to move in a mated position either refuses or lies."""
    session = uci.session(fake_options())
    result = session.analyse("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1", uci.Limit(movetime_ms=10))
    assert result["ok"]
    assert result["terminal"] == "checkmate"
    assert result["score"]["value"] == uci.MATE_VALUE
    assert not session.is_open   # never even started


def test_a_position_that_is_not_a_position_is_an_error_not_a_crash():
    session = uci.session(fake_options())
    result = session.analyse("not a fen", uci.Limit(movetime_ms=10))
    assert not result["ok"]
    assert "not a position" in result["error"]


def test_a_missing_binary_is_reported_and_not_raised():
    session = uci.session(uci.Options(path=str(Path(__file__).with_name("nope.exe"))))
    result = session.analyse(chess.STARTING_FEN, uci.Limit(movetime_ms=10))
    assert not result["ok"]
    assert result["error"]


def test_no_engine_configured_says_so():
    session = uci.session(uci.Options(path=""))
    result = session.analyse(chess.STARTING_FEN, uci.Limit(movetime_ms=10))
    assert not result["ok"]
    assert "no engine configured" in result["error"]


def test_the_session_is_reused_across_calls():
    """The reason a session exists: eighty searches, one process."""
    first = uci.session(fake_options())
    first.analyse(chess.STARTING_FEN, uci.Limit(movetime_ms=10))
    second = uci.session(fake_options())
    assert second is first
    assert second.is_open


def test_changing_the_options_restarts_the_engine():
    first = uci.session(fake_options())
    first.open()
    second = uci.session(fake_options(threads=2))
    assert second is not first
    assert not first.is_open


def test_multipv_alone_does_not_restart_the_engine():
    """It is a per-call argument, not a process property."""
    first = uci.session(fake_options(multipv=1))
    first.open()
    second = uci.session(fake_options(multipv=4))
    assert second is first
    assert second.options.multipv == 4


def test_limit_always_bounds_the_search():
    """An engine told to think with no limit never returns."""
    empty = uci.Limit(movetime_ms=0, depth=0, nodes=0).to_engine_limit()
    assert empty.time == 0.5


# --------------------------------------------------------------------------
# Discovery
# --------------------------------------------------------------------------


def test_probing_something_that_is_not_an_engine_fails_cleanly(tmp_path):
    not_an_engine = tmp_path / "stockfish.txt"
    not_an_engine.write_text("this is not a chess engine\n", encoding="utf-8")
    discovery.clear_cache()
    candidate = discovery.probe(str(not_an_engine), timeout=2.0)
    assert not candidate.ok
    assert candidate.error


def test_probing_a_path_that_does_not_exist_says_not_found(tmp_path):
    candidate = discovery.probe(str(tmp_path / "absent"), timeout=1.0)
    assert not candidate.ok
    assert candidate.error == "not found"


def test_probe_results_are_cached_by_file_identity(tmp_path):
    binary = tmp_path / "stockfish.txt"
    binary.write_text("x", encoding="utf-8")
    discovery.clear_cache()
    discovery.probe(str(binary), timeout=1.0)
    signature_count = len(discovery._probe_cache)
    discovery.probe(str(binary), timeout=1.0)
    assert len(discovery._probe_cache) == signature_count


def test_a_configured_engine_that_fails_is_still_reported(tmp_path):
    """A path the user typed and that does not work is a message, not a gap."""
    broken = tmp_path / "stockfish.txt"
    broken.write_text("x", encoding="utf-8")
    discovery.clear_cache()
    found = discovery.find_engines(str(broken), probe_all=False, timeout=1.0)
    assert found
    assert found[0].source == "configured" or any(
        entry.source == "configured" for entry in found
    )
    configured = next(entry for entry in found if entry.source == "configured")
    assert not configured.ok


def test_an_engine_that_needs_arguments_is_probed_with_them():
    """Lc0 wants a weights file. Probed bare it looks broken, and is not.

    The test engine is the same shape -- an interpreter that is only an engine
    when handed a script -- so it is exactly the case that would be reported as
    "not a working UCI engine" if the arguments were dropped on the way.
    """
    discovery.clear_cache()
    bare = discovery.probe(sys.executable, timeout=3.0)
    assert not bare.ok

    with_args = discovery.probe(sys.executable, [FAKE_ENGINE], timeout=10.0)
    assert with_args.ok
    assert with_args.name == "FakeFish 1.0"
    assert with_args.args == [FAKE_ENGINE]


def test_the_bridge_carries_the_arguments_through():
    reply = json.loads(bridge.engine_status_json(json.dumps({
        "path": sys.executable, "args": [FAKE_ENGINE], "probe_all": False,
    })))
    assert reply["ok"] is True
    assert reply["available"] is True
    assert reply["selected"]["name"] == "FakeFish 1.0"


def test_display_name_falls_back_to_the_file_name():
    candidate = discovery.Candidate(path="/opt/bin/stockfish-17-avx2")
    assert candidate.display_name == "stockfish-17-avx2"


def test_finding_engines_on_a_machine_without_any_is_not_an_error():
    """The Phase 6 acceptance criterion, as a test."""
    reply = json.loads(bridge.engine_status_json(json.dumps({"probe_all": False})))
    assert reply["ok"] is True
    assert isinstance(reply["available"], bool)


# --------------------------------------------------------------------------
# The bridge
# --------------------------------------------------------------------------


def test_bridge_status_reports_the_configured_engine():
    reply = json.loads(bridge.engine_status_json(json.dumps({"path": sys.executable})))
    assert reply["ok"] is True
    assert reply["engines"]
    assert reply["user_dir"].endswith(os.path.join(".chessbook", "engines"))


def test_bridge_analyse_returns_a_line():
    request = {
        "fen": "4k3/8/8/8/3q4/8/8/3RK3 w - - 0 1",
        "options": {"path": sys.executable, "args": [FAKE_ENGINE]},
        "limit": {"movetime_ms": 10},
        "multipv": 2,
    }
    reply = json.loads(bridge.engine_analyse_json(json.dumps(request)))
    assert reply["ok"] is True
    assert reply["analysis"]["best_san"] == "Rxd4"
    assert reply["engine"]["name"] == "FakeFish 1.0"


def test_bridge_plan_and_review_round_trip_without_an_engine():
    game = linear_game(["e4", "e5", "Nf3"])
    planned = json.loads(bridge.engine_plan_json(json.dumps({"game": game.to_dict()})))
    assert planned["ok"] is True
    plan = analysis.Plan.from_dict(planned["plan"])
    assert len(plan.moves) == 3

    evaluations = evaluations_for(plan, dict.fromkeys(plan.positions, 0))
    evaluations[plan.moves[1].fen_after]["score"]["value"] = 900
    reviewed = json.loads(bridge.engine_review_json(json.dumps({
        "game": game.to_dict(),
        "plan": planned["plan"],
        "evaluations": evaluations,
    })))
    assert reviewed["ok"] is True
    assessments = reviewed["review"]["assessments"]
    assert any(a["category"] == "blunder" for a in assessments)


def test_bridge_analyse_game_runs_end_to_end():
    game = linear_game(["e4", "e5", "Nf3", "Nc6", "Bc4", "Bc5"])
    request = {
        "game": game.to_dict(),
        "options": {"path": sys.executable, "args": [FAKE_ENGINE]},
        "limit": {"movetime_ms": 10},
        "include_variations": False,
    }
    reply = json.loads(bridge.engine_analyse_game_json(json.dumps(request)))
    assert reply["ok"] is True
    assert reply["engine_error"] == ""
    assert reply["analysed"] == reply["planned"] == 7
    assert len(reply["review"]["assessments"]) == 6
    assert reply["review"]["summary"]["white"]["moves"] == 3


def test_bridge_analyse_game_stops_at_the_first_dead_engine():
    """Eighty copies of the same failure help nobody and take a minute."""
    game = linear_game(["e4", "e5", "Nf3", "Nc6"])
    request = {
        "game": game.to_dict(),
        "options": {"path": str(Path(__file__).with_name("absent"))},
        "limit": {"movetime_ms": 10},
        "include_variations": False,
    }
    reply = json.loads(bridge.engine_analyse_game_json(json.dumps(request)))
    assert reply["ok"] is True          # the call worked; the engine did not
    assert reply["engine_error"]
    assert reply["analysed"] == 1
    assert reply["review"]["assessments"] == []


def test_bridge_close_is_safe_with_no_engine_running():
    uci.close_session()
    reply = json.loads(bridge.engine_close_json())
    assert reply["ok"] is True
    assert reply["closed"] is True


def test_bridge_step_is_the_same_call_as_analyse():
    request = json.dumps({
        "fen": chess.STARTING_FEN,
        "options": {"path": sys.executable, "args": [FAKE_ENGINE]},
        "limit": {"movetime_ms": 10},
    })
    assert json.loads(bridge.engine_step_json(request))["ok"] is True


def test_a_malformed_request_comes_back_as_a_failed_reply():
    reply = json.loads(bridge.engine_analyse_json("{not json"))
    assert reply["ok"] is False
    assert reply["error"]


# --------------------------------------------------------------------------
# Against a real engine, when this machine has one
# --------------------------------------------------------------------------


def _real_engine() -> str:
    """A real engine to check against, if this machine has one.

    ``CHESSBOOK_TEST_ENGINE`` comes first so that an engine kept somewhere
    discovery does not look -- unpacked beside a checkout, say -- can still be
    used, without teaching the domain module about anybody's directory layout.
    """
    from_env = os.environ.get("CHESSBOOK_TEST_ENGINE", "")
    if from_env:
        return from_env
    found = discovery.best_engine()
    return found.path if found else ""


@pytest.mark.slow
@pytest.mark.skipif(not _real_engine(), reason="no UCI engine installed")
def test_a_real_engine_searches_deeper_than_the_fake():
    """Kept honest against the article rather than only against the fake.

    Skipped where there is no engine, which includes the CI container. That is
    the point of the fake: this test is the confirmation, not the coverage.
    """
    session = uci.session(uci.Options(path=_real_engine()))
    result = session.analyse("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1",
                             uci.Limit(movetime_ms=300))
    assert result["ok"], result["error"]
    assert result["best_san"]
    assert result["depth"] > 1


@pytest.mark.slow
@pytest.mark.skipif(not _real_engine(), reason="no UCI engine installed")
def test_a_real_engine_sees_a_mate_further_out_than_the_fake_can():
    """King and queen against king: mate in six, and nothing is en prise.

    The fake engine only ever reports a mate one move away, because that is as
    far as one ply of material sees. This is the test that would catch the
    ``Mate(n)`` conversion being wrong for any n but one -- and the ordering
    that makes a faster mate outrank a slower one comes from the same code.
    """
    session = uci.session(uci.Options(path=_real_engine()))
    result = session.analyse("7k/8/8/8/8/8/6Q1/6K1 w - - 0 1",
                             uci.Limit(movetime_ms=500), multipv=1)
    assert result["ok"], result["error"]
    assert result["score"]["mate"] is not None
    assert result["score"]["mate"] > 1
    assert result["score"]["value"] > 9000
    assert result["score"]["text"].startswith("#")
