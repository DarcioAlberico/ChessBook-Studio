"""Tests for editing a game tree.

These operations restructure analysis, which means they can lose it. Every test
here asserts on the *whole* tree after the edit, not just the part that was
supposed to change: an edit that promotes the right line and quietly drops a
sibling variation would pass a narrower test and corrupt a book.
"""

from __future__ import annotations

import pytest

from sigil_chess.core.edit import (
    delete_from,
    delete_variation,
    demote_to_variation,
    move_at,
    promote_variation,
    set_comment,
    set_nags,
)
from sigil_chess.core.game import Game
from sigil_chess.core.pgn import game_to_pgn, parse_pgn_text

HEADER = '[Event "T"][White "A"][Black "B"][Result "*"]\n\n'

#: 2.Nf3 on the main line, with 2.Bc4 and 2.d4 as alternatives.
BRANCHED = HEADER + "1. e4 e5 2. Nf3 (2. Bc4 Nc6 3. Qh5) (2. d4 exd4) 2... Nc6 3. Bb5 *\n"


def game(pgn: str = BRANCHED) -> Game:
    report = parse_pgn_text(pgn)
    assert report.games
    return report.games[0]


def line(g: Game) -> list[str]:
    return [m.san for m in g.moves]


def variations(g: Game, index: int) -> list[list[str]]:
    return [[m.san for m in v] for v in g.moves[index].variations]


# --------------------------------------------------------------------------
# Addressing
# --------------------------------------------------------------------------


def test_a_path_addresses_the_main_line():
    assert move_at(game(), [0]).san == "e4"
    assert move_at(game(), [4]).san == "Bb5"


def test_a_path_addresses_inside_a_variation():
    assert move_at(game(), [2, 0, 0]).san == "Bc4"
    assert move_at(game(), [2, 0, 2]).san == "Qh5"
    assert move_at(game(), [2, 1, 1]).san == "exd4"


def test_a_path_off_the_end_is_none_rather_than_an_error():
    assert move_at(game(), [99]) is None
    assert move_at(game(), [2, 9, 0]) is None
    assert move_at(game(), []) is None


# --------------------------------------------------------------------------
# Promotion
# --------------------------------------------------------------------------


def test_promoting_a_variation_swaps_it_with_the_main_line():
    result = promote_variation(game(), [2, 0, 0])
    assert result.ok
    assert line(result.game) == ["e4", "e5", "Bc4", "Nc6", "Qh5"]


def test_the_displaced_line_becomes_a_variation_rather_than_being_lost():
    result = promote_variation(game(), [2, 0, 0])
    assert ["Nf3", "Nc6", "Bb5"] in variations(result.game, 2)


def test_sibling_variations_survive_a_promotion():
    """The line that was not promoted must still be there. This is the failure
    that a test asserting only on the main line would miss."""
    result = promote_variation(game(), [2, 0, 0])
    assert ["d4", "exd4"] in variations(result.game, 2)
    assert len(variations(result.game, 2)) == 2


def test_promoting_the_second_variation_picks_the_right_one():
    result = promote_variation(game(), [2, 1, 0])
    assert line(result.game) == ["e4", "e5", "d4", "exd4"]
    assert ["Bc4", "Nc6", "Qh5"] in variations(result.game, 2)
    assert ["Nf3", "Nc6", "Bb5"] in variations(result.game, 2)


def test_promotion_is_reversible():
    once = promote_variation(game(), [2, 0, 0])
    # The old main line is now a variation; promoting it back restores it.
    index = variations(once.game, 2).index(["Nf3", "Nc6", "Bb5"])
    twice = promote_variation(once.game, [2, index, 0])
    assert line(twice.game) == ["e4", "e5", "Nf3", "Nc6", "Bb5"]
    assert sorted(variations(twice.game, 2)) == sorted(
        [["Bc4", "Nc6", "Qh5"], ["d4", "exd4"]]
    )


def test_the_returned_path_points_at_the_promoted_move():
    result = promote_variation(game(), [2, 0, 0])
    assert move_at(result.game, result.path).san == "Bc4"


def test_promoting_the_main_line_is_refused_not_silently_wrong():
    result = promote_variation(game(), [2])
    assert not result.ok
    assert "main line" in result.message


def test_promoting_a_path_that_does_not_exist_is_refused():
    assert not promote_variation(game(), [2, 9, 0]).ok
    assert not promote_variation(game(), [99, 0, 0]).ok


# --------------------------------------------------------------------------
# Demotion
# --------------------------------------------------------------------------


def test_demoting_swaps_the_main_line_with_its_first_variation():
    result = demote_to_variation(game(), [2])
    assert result.ok
    assert line(result.game) == ["e4", "e5", "Bc4", "Nc6", "Qh5"]
    assert ["Nf3", "Nc6", "Bb5"] in variations(result.game, 2)


def test_demoting_a_line_with_no_alternative_is_refused():
    """Otherwise the game would be left with a hole where its moves were."""
    result = demote_to_variation(game(HEADER + "1. e4 e5 2. Nf3 *\n"), [2])
    assert not result.ok
    assert "no variation" in result.message


# --------------------------------------------------------------------------
# Deletion
# --------------------------------------------------------------------------


def test_deleting_a_variation_leaves_the_others_alone():
    result = delete_variation(game(), [2, 0, 0])
    assert result.ok
    assert variations(result.game, 2) == [["d4", "exd4"]]
    assert line(result.game) == ["e4", "e5", "Nf3", "Nc6", "Bb5"]


def test_deleting_the_main_line_as_a_variation_is_refused():
    result = delete_variation(game(), [2])
    assert not result.ok


def test_deleting_from_a_move_truncates_the_line():
    result = delete_from(game(), [3])
    assert result.ok
    assert line(result.game) == ["e4", "e5", "Nf3"]


def test_truncating_takes_the_move_variations_with_it():
    """They were alternatives to a move that no longer exists."""
    result = delete_from(game(), [2])
    assert line(result.game) == ["e4", "e5"]
    assert result.game.moves[1].variations == []


def test_the_cursor_lands_on_the_move_before_a_cut():
    result = delete_from(game(), [3])
    assert move_at(result.game, result.path).san == "Nf3"


# --------------------------------------------------------------------------
# Renumbering
# --------------------------------------------------------------------------


def test_plies_are_contiguous_after_a_promotion():
    result = promote_variation(game(), [2, 0, 0])
    assert [m.ply for m in result.game.moves] == [1, 2, 3, 4, 5]


def test_a_variation_starts_at_the_ply_it_replaces():
    """A variation is an alternative to its branch move, not a continuation,
    so 2.Bc4 and the 2.Nf3 it replaces are both ply 3."""
    result = promote_variation(game(), [2, 0, 0])
    displaced = next(
        v for v in result.game.moves[2].variations if v[0].san == "Nf3"
    )
    assert displaced[0].ply == result.game.moves[2].ply == 3


def test_renumbering_respects_a_game_that_starts_from_a_position():
    pgn = (
        HEADER.rstrip("\n")
        + '[SetUp "1"]\n[FEN "4k3/8/8/8/8/8/4P3/4K3 w - - 0 20"]\n\n20. e4 Kd7 *\n'
    )
    result = delete_from(game(pgn), [1])
    assert result.game.moves[0].ply == 39   # move 20 for White
    assert result.game.moves[0].move_number == 20


# --------------------------------------------------------------------------
# Annotation
# --------------------------------------------------------------------------


def test_setting_a_comment():
    result = set_comment(game(), [2], "A sharp choice.")
    assert result.ok
    assert result.game.moves[2].comment_after == "A sharp choice."


def test_clearing_a_comment():
    edited = set_comment(game(), [2], "text").game
    assert set_comment(edited, [2], "").game.moves[2].comment_after == ""


def test_setting_nags_deduplicates_and_sorts():
    result = set_nags(game(), [2], [5, 1, 5, 14])
    assert result.game.moves[2].nags == [1, 5, 14]


def test_nags_outside_the_range_are_dropped():
    result = set_nags(game(), [2], [1, 300, -4])
    assert result.game.moves[2].nags == [1]


@pytest.mark.parametrize(
    "operation",
    [
        lambda g: set_comment(g, [99], "x"),
        lambda g: set_nags(g, [99], [1]),
        lambda g: delete_from(g, [99]),
    ],
)
def test_editing_a_move_that_is_not_there_is_refused(operation):
    assert not operation(game()).ok


# --------------------------------------------------------------------------
# The tree still serializes
# --------------------------------------------------------------------------


def test_an_edited_game_still_writes_valid_pgn():
    result = promote_variation(game(), [2, 0, 0])
    text = game_to_pgn(result.game)
    reparsed = parse_pgn_text(text)
    assert not reparsed.errors
    assert line(reparsed.games[0]) == ["e4", "e5", "Bc4", "Nc6", "Qh5"]


def test_an_edited_game_survives_a_json_round_trip():
    result = promote_variation(game(), [2, 0, 0])
    restored = Game.from_dict(result.game.to_dict())
    assert line(restored) == line(result.game)
    assert variations(restored, 2) == variations(result.game, 2)
