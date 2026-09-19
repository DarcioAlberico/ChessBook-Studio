"""Tests for sigil_chess.core.fen."""

from __future__ import annotations

import pytest

from sigil_chess.core.fen import (
    EMPTY_BOARD_FEN,
    STARTING_FEN,
    STARTING_PLACEMENT,
    epd_to_fen,
    fen_from_placement,
    infer_castling_from_placement,
    normalize_fen,
    parse_epd,
    parse_fen,
    placement_of,
    validate_fen,
)


def codes(report) -> set[str]:
    return {issue.code for issue in report.issues}


def error_codes(report) -> set[str]:
    return {issue.code for issue in report.errors}


# --------------------------------------------------------------------------
# Well-formed input
# --------------------------------------------------------------------------


def test_starting_position_is_clean():
    report = validate_fen(STARTING_FEN)
    assert report.ok
    assert report.issues == []
    assert report.normalized == STARTING_FEN
    assert report.inferred_fields == []


@pytest.mark.parametrize(
    "fen",
    [
        "r1bqkb1r/pppp1ppp/2n2n2/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
        "8/8/8/8/8/5k2/6q1/7K w - - 0 1",
        "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1",
        "rnbq1rk1/pp2ppbp/3p1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R w KQ - 0 9",
    ],
)
def test_legal_positions_pass(fen):
    report = validate_fen(fen)
    assert report.ok, report.errors


def test_extra_whitespace_and_quotes_are_tolerated():
    report = parse_fen(f'  "{STARTING_FEN}"  ')
    assert report.ok
    assert report.normalized == STARTING_FEN


def test_castling_is_reordered_to_canonical_form():
    report = parse_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w qKQk - 0 1")
    assert report.castling == "KQkq"


def test_side_to_move_is_case_insensitive():
    report = parse_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR W KQkq - 0 1")
    assert report.ok
    assert report.turn == "w"


# --------------------------------------------------------------------------
# Partial FEN — the diagram case
# --------------------------------------------------------------------------


def test_placement_only_infers_every_other_field():
    report = parse_fen(STARTING_PLACEMENT)
    assert report.ok
    assert report.normalized == STARTING_FEN
    assert set(report.inferred_fields) == {
        "turn",
        "castling",
        "en_passant",
        "halfmove",
        "fullmove",
    }


def test_four_field_fen_infers_only_the_clocks():
    report = parse_fen("4k3/8/8/8/8/8/8/4K3 w - -")
    assert report.ok
    assert report.inferred_fields == ["halfmove", "fullmove"]
    assert report.normalized == "4k3/8/8/8/8/8/8/4K3 w - - 0 1"


def test_five_field_fen_infers_only_the_fullmove_number():
    report = parse_fen("4k3/8/8/8/8/8/8/4K3 w - - 7")
    assert report.ok
    assert report.halfmove == 7
    assert report.inferred_fields == ["fullmove"]


def test_placement_only_infers_castling_from_home_squares():
    # Black king has left e8, so only White keeps rights.
    report = parse_fen("rnbq1bnr/pppppkpp/8/8/8/8/PPPPPPPP/RNBQKBNR")
    assert report.castling == "KQ"


def test_infer_castling_helper():
    assert infer_castling_from_placement(STARTING_PLACEMENT) == "KQkq"
    assert infer_castling_from_placement("4k3/8/8/8/8/8/8/4K3") == "-"
    assert infer_castling_from_placement("r3k3/8/8/8/8/8/8/4K2R") == "Kq"


# --------------------------------------------------------------------------
# Syntax errors
# --------------------------------------------------------------------------


def test_empty_input():
    report = parse_fen("")
    assert not report.ok
    assert "fen.empty" in error_codes(report)
    assert report.normalized is None


def test_wrong_field_count():
    report = parse_fen("4k3/8/8/8/8/8/8/4K3 w -")
    assert "fen.field_count" in error_codes(report)


def test_wrong_rank_count():
    report = parse_fen("4k3/8/8/8/8/8/4K3 w - - 0 1")
    assert "placement.rank_count" in error_codes(report)


def test_rank_that_does_not_cover_eight_squares():
    report = parse_fen("4k3/8/8/8/8/8/8/4K4 w - - 0 1")
    issues = [i for i in report.errors if i.code == "placement.rank_width"]
    assert issues and "Rank 1" in issues[0].message


def test_illegal_character_in_placement():
    report = parse_fen("4k3/8/8/8/8/8/8/4X3 w - - 0 1")
    issues = [i for i in report.errors if i.code == "placement.bad_character"]
    assert issues and "'X'" in issues[0].message


def test_consecutive_digits_are_accepted_and_normalized():
    report = parse_fen("4k3/44/8/8/8/8/8/4K3 w - - 0 1")
    assert report.ok
    assert "placement.non_canonical_run" in codes(report)
    assert report.placement == "4k3/8/8/8/8/8/8/4K3"


def test_bad_side_to_move():
    report = parse_fen("4k3/8/8/8/8/8/8/4K3 x - - 0 1")
    assert "turn.invalid" in error_codes(report)


def test_bad_castling_field():
    report = parse_fen("4k3/8/8/8/8/8/8/4K3 w KZ - 0 1")
    assert "castling.invalid" in error_codes(report)


def test_en_passant_on_the_wrong_rank():
    report = parse_fen("4k3/8/8/8/8/8/8/4K3 w - e4 0 1")
    assert "en_passant.wrong_rank" in error_codes(report)


def test_en_passant_garbage():
    report = parse_fen("4k3/8/8/8/8/8/8/4K3 w - zz 0 1")
    assert "en_passant.invalid" in error_codes(report)


def test_non_numeric_clock_is_a_warning_not_an_error():
    report = parse_fen("4k3/8/8/8/8/8/8/4K3 w - - x 1")
    assert report.ok
    assert "halfmove.invalid" in codes(report)
    assert report.halfmove == 0
    assert "halfmove" in report.inferred_fields


def test_fullmove_below_one_is_clamped():
    report = parse_fen("4k3/8/8/8/8/8/8/4K3 w - - 0 0")
    assert report.ok
    assert "fullmove.out_of_range" in codes(report)
    assert report.fullmove == 1


# --------------------------------------------------------------------------
# Semantic errors
# --------------------------------------------------------------------------


def test_missing_kings():
    report = validate_fen(EMPTY_BOARD_FEN)
    messages = {i.message for i in report.errors if i.code == "kings.missing"}
    assert messages == {"White has no king.", "Black has no king."}


def test_too_many_kings():
    report = validate_fen("4k3/8/8/8/8/8/8/3KK3 w - - 0 1")
    assert "kings.too_many" in error_codes(report)


def test_adjacent_kings_reported_once_and_clearly():
    report = validate_fen("8/8/8/4k3/4K3/8/8/8 w - - 0 1")
    assert "kings.adjacent" in error_codes(report)
    # The generic "side not to move is in check" must not pile on.
    assert "check.side_not_to_move" not in error_codes(report)


def test_side_not_to_move_is_in_check():
    # Black king on e8 is attacked by the rook on e1, yet White is to move.
    report = validate_fen("4k3/8/8/8/8/8/8/4R1K1 w - - 0 1")
    assert "check.side_not_to_move" in error_codes(report)


def test_pawn_on_back_rank():
    report = validate_fen("4k3/8/8/8/8/8/8/4K2P w - - 0 1".replace("4K2P", "4K2P"))
    assert "pawns.on_back_rank" in error_codes(report)


def test_too_many_pawns():
    report = validate_fen("4k3/8/8/8/8/PPPPPPPP/PPPPPPPP/4K3 w - - 0 1")
    assert "pawns.too_many" in error_codes(report)


def test_castling_right_without_a_rook():
    # White king on e1 but no rook on h1.
    report = validate_fen("4k3/8/8/8/8/8/8/4K3 w K - 0 1")
    issues = [i for i in report.errors if i.code == "castling.no_rook"]
    assert issues and issues[0].square == "h1"


def test_castling_right_without_the_king_at_home():
    report = validate_fen("4k3/8/8/8/8/8/8/R5K1 w Q - 0 1")
    issues = [i for i in report.errors if i.code == "castling.no_king"]
    assert issues and issues[0].square == "e1"


def test_en_passant_with_the_wrong_side_to_move():
    # e6 means Black just double-stepped, so it must be White to move.
    report = validate_fen("4k3/8/4P3/4p3/8/8/8/4K3 b - e6 0 1")
    assert "en_passant.wrong_side" in error_codes(report)


def test_en_passant_without_the_pawn_that_moved():
    report = validate_fen("4k3/8/8/8/8/8/8/4K3 w - e6 0 1")
    issues = [i for i in report.errors if i.code == "en_passant.no_pawn"]
    assert issues and issues[0].square == "e5"


def test_valid_en_passant_passes():
    report = validate_fen(
        "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq e6 0 2"
    )
    assert report.ok, report.errors


# --------------------------------------------------------------------------
# Warnings
# --------------------------------------------------------------------------


def test_unreachable_material_is_a_warning_not_an_error():
    # Three light-squared bishops with all eight pawns still on the board.
    report = validate_fen("4k3/8/8/8/2B5/4B3/PPPPPPPP/4K1B1 w - - 0 1")
    assert report.ok, report.errors
    assert "material.unreachable" in codes(report)


def test_legal_promotion_heavy_position_does_not_warn():
    # Three white queens, five pawns missing — reachable.
    report = validate_fen("4k3/8/8/8/8/1QQ5/3PPP2/4K3 w - - 0 1")
    assert report.ok
    assert "material.unreachable" not in codes(report)


# --------------------------------------------------------------------------
# Chess960 / X-FEN
# --------------------------------------------------------------------------


def test_file_letter_castling_switches_to_chess960():
    report = parse_fen("bqnbnrkr/pppppppp/8/8/8/8/PPPPPPPP/BQNBNRKR w HFhf - 0 1")
    assert report.ok, report.errors
    assert report.chess960
    assert report.castling == "HFhf"


def test_chess960_skips_the_standard_castling_home_check():
    report = validate_fen("bqnbnrkr/pppppppp/8/8/8/8/PPPPPPPP/BQNBNRKR w HFhf - 0 1")
    assert report.ok, report.errors


# --------------------------------------------------------------------------
# Convenience functions
# --------------------------------------------------------------------------


def test_normalize_fen_round_trip():
    assert normalize_fen(STARTING_PLACEMENT) == STARTING_FEN


def test_normalize_fen_raises_on_a_bad_placement():
    with pytest.raises(ValueError, match="8 ranks"):
        normalize_fen("garbage")


def test_normalize_fen_raises_on_a_bad_field_count():
    with pytest.raises(ValueError, match="1, 4, 5 or 6 fields"):
        normalize_fen("not a fen")


def test_placement_of():
    assert placement_of(STARTING_FEN) == STARTING_PLACEMENT


def test_fen_from_placement_defaults_to_inferred_castling():
    assert fen_from_placement(STARTING_PLACEMENT) == STARTING_FEN


def test_fen_from_placement_with_explicit_fields():
    result = fen_from_placement(
        "4k3/8/8/8/8/8/8/4K3", turn="b", castling="-", halfmove=12, fullmove=34
    )
    assert result == "4k3/8/8/8/8/8/8/4K3 b - - 12 34"


def test_report_board_is_usable():
    board = validate_fen(STARTING_FEN).board()
    assert board is not None
    assert board.fen() == STARTING_FEN


def test_report_serializes_for_the_cpp_bridge():
    payload = validate_fen("4k3/8/8/8/8/8/8/4K3 w K - 0 1").to_dict()
    assert payload["ok"] is False
    assert payload["normalized"] == "4k3/8/8/8/8/8/8/4K3 w K - 0 1"
    assert any(i["code"] == "castling.no_rook" for i in payload["issues"])


# --------------------------------------------------------------------------
# EPD
# --------------------------------------------------------------------------


def test_parse_epd_with_operations():
    record = parse_epd(
        '2rq1rk1/pp1bppbp/3p1np1/8/3NP3/1BN1BP2/PPPQ2PP/2KR3R w - - '
        'bm Nd5; id "Sharpen Your Tactics 12"; c0 "White to play";'
    )
    assert record.ok, record.issues
    assert record.best_moves == ["Nd5"]
    assert record.identifier == "Sharpen Your Tactics 12"
    assert record.operations["c0"] == '"White to play"'
    assert record.fen.endswith(" w - - 0 1")


def test_epd_semicolon_inside_a_quoted_operand():
    record = parse_epd('4k3/8/8/8/8/8/8/4K3 w - - c0 "mate in 3; see note"; id "x";')
    assert record.operations["c0"] == '"mate in 3; see note"'
    assert record.identifier == "x"


def test_epd_hmvc_and_fmvn_complete_the_fen():
    record = parse_epd("4k3/8/8/8/8/8/8/4K3 w - - hmvc 14; fmvn 42;")
    assert record.fen == "4k3/8/8/8/8/8/8/4K3 w - - 14 42"


def test_epd_without_operations():
    record = parse_epd("4k3/8/8/8/8/8/8/4K3 w - -")
    assert record.ok
    assert record.operations == {}
    assert record.fen == "4k3/8/8/8/8/8/8/4K3 w - - 0 1"


def test_truncated_epd():
    record = parse_epd("4k3/8/8/8/8/8/8/4K3 w")
    assert not record.ok
    assert any(i.code == "epd.truncated" for i in record.issues)


def test_epd_to_fen_helper():
    assert epd_to_fen("4k3/8/8/8/8/8/8/4K3 w - - id \"x\";") == "4k3/8/8/8/8/8/8/4K3 w - - 0 1"


def test_epd_to_fen_raises_on_bad_input():
    with pytest.raises(ValueError):
        epd_to_fen("garbage")


def test_epd_record_serializes():
    payload = parse_epd('4k3/8/8/8/8/8/8/4K3 w - - bm Kd2; id "t1";').to_dict()
    assert payload["ok"] is True
    assert payload["id"] == "t1"
    assert payload["best_moves"] == ["Kd2"]
    assert payload["fen"] == "4k3/8/8/8/8/8/8/4K3 w - - 0 1"


def test_epd_non_numeric_counters_fall_back_to_defaults():
    record = parse_epd("4k3/8/8/8/8/8/8/4K3 w - - hmvc abc; fmvn ---;")
    assert record.fen == "4k3/8/8/8/8/8/8/4K3 w - - 0 1"


# --------------------------------------------------------------------------
# Defensive paths
# --------------------------------------------------------------------------


def test_warnings_property_separates_severities():
    report = parse_fen("4k3/44/8/8/8/8/8/4K3 w - - 0 1")
    assert [i.code for i in report.warnings] == ["placement.non_canonical_run"]
    assert report.errors == []


def test_board_is_none_when_the_fen_never_parsed():
    assert parse_fen("").board() is None


def test_empty_rank_between_slashes():
    report = parse_fen("4k3//8/8/8/8/8/4K3 w - - 0 1")
    assert "placement.empty_rank" in error_codes(report)


def test_duplicate_castling_flag_is_a_warning():
    report = parse_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KKQkq - 0 1")
    assert report.ok
    assert "castling.duplicate" in codes(report)
    assert report.castling == "KQkq"


def test_placement_of_raises_on_garbage():
    with pytest.raises(ValueError, match="8 ranks"):
        placement_of("garbage")


def test_fen_from_placement_raises_on_garbage():
    with pytest.raises(ValueError):
        fen_from_placement("garbage")


def test_infer_castling_on_an_unparseable_placement_returns_none_rights():
    assert infer_castling_from_placement("garbage") == "-"


def test_triple_check_is_rejected():
    # The rook on e1 and both knights attack the black king at once. No single
    # move creates three checkers, so this fires both check diagnostics.
    report = validate_fen("4k3/8/3N1N2/8/8/8/8/4RK2 b - - 0 1")
    assert not report.ok
    assert "check.too_many_checkers" in error_codes(report)
    assert "check.impossible" in error_codes(report)


def test_explicit_chess960_flag_is_respected():
    report = parse_fen(STARTING_FEN, chess960=True)
    assert report.ok
    assert report.chess960


def test_explicit_chess960_false_overrides_file_letter_detection():
    report = parse_fen(
        "bqnbnrkr/pppppppp/8/8/8/8/PPPPPPPP/BQNBNRKR w HFhf - 0 1", chess960=False
    )
    assert report.chess960 is False
