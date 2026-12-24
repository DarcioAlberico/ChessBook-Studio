"""Resolving a caret offset in PGN text to a board position.

The board in the PGN tab is only useful if it is right. These tests exist
because the two ways to be wrong -- showing the main line while the caret is
in a variation, and showing the previous game's position -- both produce a
board that looks entirely plausible.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import json

import chess
import pytest

from sigil_chess.bridge import caret_position_json
from sigil_chess.core.caret import resolve_caret
from sigil_chess.core.fen import STARTING_FEN

SIMPLE = '[Event "Test"]\n[Result "*"]\n\n1. e4 e5 2. Nf3 Nc6 *\n'


def fen_after(*sans: str, start: str | None = None) -> str:
    board = chess.Board(start) if start else chess.Board()
    for san in sans:
        board.push_san(san)
    return board.fen()


# --------------------------------------------------------------------------
# The basics
# --------------------------------------------------------------------------


def test_empty_text_is_the_starting_position():
    assert resolve_caret("", 0).fen == STARTING_FEN


def test_caret_in_the_headers_has_not_started_the_game():
    result = resolve_caret(SIMPLE, SIMPLE.index("Result"))
    assert result.fen == STARTING_FEN
    assert result.ply == 0
    assert result.san == ""


def test_caret_after_a_move_shows_that_move():
    result = resolve_caret(SIMPLE, SIMPLE.index("e4") + 2)
    assert result.fen == fen_after("e4")
    assert result.san == "e4"
    assert result.ply == 1


def test_caret_at_the_end_shows_the_final_position():
    result = resolve_caret(SIMPLE, len(SIMPLE))
    assert result.fen == fen_after("e4", "e5", "Nf3", "Nc6")
    assert result.ply == 4


def test_offset_past_the_end_is_clamped_not_an_error():
    assert resolve_caret(SIMPLE, 10_000).fen == fen_after("e4", "e5", "Nf3", "Nc6")


def test_move_numbers_and_results_are_not_moves():
    # The caret sits just after "2." -- still two plies in, not three.
    result = resolve_caret(SIMPLE, SIMPLE.index("2.") + 2)
    assert result.ply == 2
    assert result.san == "e5"


# --------------------------------------------------------------------------
# Variations -- the case that silently shows a wrong-but-plausible board
# --------------------------------------------------------------------------


VARIATION = '[Event "V"]\n\n1. e4 e5 2. Nf3 (2. Bc4 Bc5 3. d3) 2... Nc6 *\n'


def test_caret_inside_a_variation_follows_the_variation():
    result = resolve_caret(VARIATION, VARIATION.index("Bc5") + 3)
    assert result.fen == fen_after("e4", "e5", "Bc4", "Bc5")
    assert result.in_variation is True
    assert result.san == "Bc5"


def test_leaving_a_variation_restores_the_main_line():
    result = resolve_caret(VARIATION, VARIATION.index("Nc6") + 3)
    assert result.fen == fen_after("e4", "e5", "Nf3", "Nc6")
    assert result.in_variation is False


def test_a_variation_replaces_the_move_before_it_rather_than_following_it():
    # 2. Bc4 is an alternative to 2. Nf3, not a move played after it. If the
    # bracket did not take Nf3 back, Bc4 would be illegal and the board would
    # freeze one move early.
    result = resolve_caret(VARIATION, VARIATION.index("Bc4") + 3)
    assert result.fen == fen_after("e4", "e5", "Bc4")
    assert result.unread_token == ""


NESTED = "1. d4 Nf6 2. c4 (2. Nf3 (2. Bg5 Ne4) 2... e6) 2... e6 *\n"


def test_nested_variations_unwind_in_order():
    inner = resolve_caret(NESTED, NESTED.index("Ne4") + 3)
    assert inner.fen == fen_after("d4", "Nf6", "Bg5", "Ne4")

    # Back out one level: 2. Nf3 e6, not 2. Bg5 e6.
    outer = resolve_caret(NESTED, NESTED.index("e6)") + 2)
    assert outer.fen == fen_after("d4", "Nf6", "Nf3", "e6")

    # And back to the main line.
    main = resolve_caret(NESTED, len(NESTED))
    assert main.fen == fen_after("d4", "Nf6", "c4", "e6")


# --------------------------------------------------------------------------
# Several games in one file
# --------------------------------------------------------------------------


TWO_GAMES = (
    '[Event "First"]\n[Result "1-0"]\n\n1. e4 e5 2. Qh5 Nc6 3. Bc4 Nf6 4. Qxf7# 1-0\n'
    '\n[Event "Second"]\n[Result "0-1"]\n\n1. d4 d5 2. c4 e6 0-1\n'
)


def test_the_second_game_starts_over_from_the_initial_array():
    result = resolve_caret(TWO_GAMES, TWO_GAMES.index("d4") + 2)
    assert result.fen == fen_after("d4")
    assert result.game_index == 1
    assert result.ply == 1


def test_the_first_game_is_unaffected_by_the_second():
    result = resolve_caret(TWO_GAMES, TWO_GAMES.index("Qh5") + 3)
    assert result.game_index == 0
    assert result.fen == fen_after("e4", "e5", "Qh5")


def test_caret_in_the_second_games_headers_reports_the_second_game():
    result = resolve_caret(TWO_GAMES, TWO_GAMES.index('"Second"'))
    assert result.game_index == 1
    assert result.fen == STARTING_FEN


# --------------------------------------------------------------------------
# Games that do not start from the initial array
# --------------------------------------------------------------------------


ENDGAME_FEN = "8/8/8/4k3/8/8/4P3/4K3 w - - 0 1"
SETUP = f'[SetUp "1"]\n[FEN "{ENDGAME_FEN}"]\n\n1. e4 Kd6 *\n'


def test_a_setup_position_is_replayed_from_its_own_fen():
    result = resolve_caret(SETUP, SETUP.index("Kd6") + 3)
    assert result.fen == fen_after("e4", "Kd6", start=ENDGAME_FEN)
    assert result.ply == 2


def test_caret_in_the_headers_of_a_setup_game_shows_the_setup_position():
    result = resolve_caret(SETUP, SETUP.index("SetUp"))
    assert result.fen == chess.Board(ENDGAME_FEN).fen()


def test_an_unreadable_fen_header_falls_back_rather_than_failing():
    broken = '[FEN "not a position at all"]\n\n1. e4 *\n'
    assert resolve_caret(broken, len(broken)).fen == fen_after("e4")


# --------------------------------------------------------------------------
# Text that is mid-edit
# --------------------------------------------------------------------------


def test_a_half_typed_move_holds_the_last_real_position():
    typing = "1. e4 e5 2. Nf"
    result = resolve_caret(typing, len(typing))
    assert result.fen == fen_after("e4", "e5")
    assert result.unread_token == "Nf"


def test_an_illegal_move_stops_replay_and_names_the_token():
    result = resolve_caret("1. e4 e5 2. Qz9 Nf6", 19)
    assert result.fen == fen_after("e4", "e5")
    assert result.unread_token == "Qz9"


def test_caret_inside_a_comment_shows_the_position_before_it():
    text = "1. e4 e5 { White has the centre and Black"
    result = resolve_caret(text, len(text))
    assert result.fen == fen_after("e4", "e5")


def test_comments_between_moves_do_not_shift_the_position():
    text = "1. e4 {best by test} e5 {symmetrical} 2. Nf3"
    result = resolve_caret(text, len(text))
    assert result.fen == fen_after("e4", "e5", "Nf3")


def test_nags_and_evaluation_symbols_are_skipped():
    text = "1. e4 $1 e5 $10 2. Nf3 !? Nc6 +="
    result = resolve_caret(text, len(text))
    assert result.fen == fen_after("e4", "e5", "Nf3", "Nc6")


def test_a_semicolon_comment_ends_at_the_newline_not_the_file():
    text = "1. e4 ; this is a comment about e4\ne5 2. Nf3\n"
    result = resolve_caret(text, len(text))
    assert result.fen == fen_after("e4", "e5", "Nf3")


def test_a_percent_escape_line_is_not_movetext():
    text = "1. e4 e5\n%this line is reserved and says Nf3 Nc6\n2. Nf3\n"
    result = resolve_caret(text, len(text))
    assert result.fen == fen_after("e4", "e5", "Nf3")


# --------------------------------------------------------------------------
# The bridge
# --------------------------------------------------------------------------


def test_bridge_returns_the_same_answer_as_the_domain():
    offset = SIMPLE.index("Nf3") + 3
    reply = json.loads(caret_position_json(json.dumps({"text": SIMPLE, "offset": offset})))
    assert reply["ok"] is True
    assert reply["fen"] == resolve_caret(SIMPLE, offset).fen
    assert reply["san"] == "Nf3"


@pytest.mark.parametrize(
    "request_json",
    ['{"text": "1. e4", "offset": "not a number"}', "{not json at all}"],
)
def test_bridge_reports_bad_input_as_data_not_an_exception(request_json):
    reply = json.loads(caret_position_json(request_json))
    assert reply["ok"] is False
    assert reply["error"]


def test_bridge_tolerates_a_missing_offset():
    reply = json.loads(caret_position_json(json.dumps({"text": SIMPLE})))
    assert reply["ok"] is True
    assert reply["fen"] == STARTING_FEN


@pytest.mark.parametrize(
    ("movetext", "san", "ply"),
    [
        ("1. e4 {a {nested} note} e5", "e4", 1),  # "note" is where reading stops
        ("1. e4 } e5", "e5", 2),
        ("1. e4 <reserved", "e4", 1),
        ("1. e4 ; e5", "e4", 1),  # the comment runs to the end of the text
        ("1. e4 ;\ne5", "e5", 2),
        ("% e4\n1. d4", "d4", 1),
        ("1. d4\n% d5", "d4", 1),
        ("1. e4 %x\ne5", "e4", 1),  # only the first column escapes a line
        ("1. e4 {open", "e4", 1),
        ("1. e4 {}e5", "e5", 2),
        ("1. e4 $1 e5 1/2-1/2", "e5", 2),
        ("1. e4 e5 2. Ke3", "e5", 2),
    ],
)
def test_the_last_move_read_and_its_number(movetext, san, ply):
    found = resolve_caret(movetext, len(movetext))
    assert (found.san, found.ply) == (san, ply)


def test_a_negative_offset_is_the_beginning():
    assert resolve_caret("1. e4 e5", -3).ply == 0
