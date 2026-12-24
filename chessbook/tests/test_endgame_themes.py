"""Tests for endgame classification and theme detection.

Both modules make claims about chess positions, so the tests assert against
positions rather than against the code's own vocabulary: a rook ending is a
rook ending because of what is on the board, not because a family string says
so.
"""

from __future__ import annotations

import pytest

from sigil_chess.core.endgame import (
    ENDGAME_POINTS,
    EndgameResult,
    Material,
    classify_endgame,
    material_from_fen,
)
from sigil_chess.core.game import Game
from sigil_chess.core.pgn import parse_pgn_text
from sigil_chess.core.themes import (
    MINIATURE_MOVES,
    THEMES,
    ThemeTag,
    collect_themes,
    normalize,
    theme_name,
)


def game_from(pgn: str) -> Game:
    report = parse_pgn_text(pgn)
    assert report.games, "test PGN produced no games"
    return report.games[0]


def study(fen: str) -> Game:
    return Game(start_fen=fen)


def header(**tags) -> str:
    rows = {"Event": "T", "White": "A", "Black": "B", "Result": "*"}
    rows.update(tags)
    return "".join(f'[{k} "{v}"]\n' for k, v in rows.items())


# --------------------------------------------------------------------------
# Material
# --------------------------------------------------------------------------


def test_material_counts_both_sides_from_the_piece_field():
    white, black = material_from_fen("4k3/pp6/8/8/8/8/5PPP/R3K2R w KQ - 0 1")
    assert white == Material(rooks=2, pawns=3)
    assert black == Material(pawns=2)


def test_material_code_omits_a_count_of_one():
    assert Material(rooks=1, pawns=1).code == "R+P"
    assert Material(rooks=2, pawns=3).code == "2R+3P"


def test_material_code_names_a_lone_king():
    assert Material().code == "K"


def test_material_orders_pieces_high_to_low():
    code = Material(queens=1, rooks=1, bishops=1, knights=1, pawns=1).code
    assert code == "Q+R+B+N+P"


def test_points_ignore_pawns():
    assert Material(rooks=2, pawns=8).points == 10


# --------------------------------------------------------------------------
# Where the endgame starts
# --------------------------------------------------------------------------


def test_queen_and_rook_each_is_not_yet_an_endgame():
    # 14 points, one above the threshold.
    assert classify_endgame(study("3qk2r/8/8/8/8/8/8/3QK2R w - - 0 1")).reached is False


def test_two_rooks_and_a_minor_is_an_endgame():
    # Exactly 13 points, the boundary the threshold names.
    result = classify_endgame(study("r3k1nr/8/8/8/8/8/8/R3K1NR w - - 0 1"))
    assert result.reached
    assert Material(rooks=2, knights=1).points == ENDGAME_POINTS


def test_a_full_game_is_not_an_endgame_at_move_one():
    game = game_from(header() + "\n1. e4 e5 2. Nf3 Nc6 *\n")
    assert classify_endgame(game).reached is False


def test_the_endgame_is_found_at_the_first_position_that_qualifies():
    """Queen and rook each is 14 points — a middlegame by one point. Only when
    the queens come off does either side drop to the threshold."""
    setup = '[SetUp "1"]\n[FEN "3qk2r/8/8/8/8/8/8/3QK2R w Kk - 0 1"]\n'
    result = classify_endgame(game_from(header() + setup + "\n1. Qxd8+ Kxd8 *\n"))
    assert result.reached
    assert result.ply == 2  # not until Black recaptures and both queens are gone
    assert result.white.queens == 0 and result.black.queens == 0
    assert result.code == "R vs R"


def test_a_study_is_an_endgame_from_its_own_first_position():
    result = classify_endgame(study("8/8/4k3/8/8/4K3/4P3/8 w - - 0 1"))
    assert result.reached and result.ply == 0


# --------------------------------------------------------------------------
# Codes and families
# --------------------------------------------------------------------------


@pytest.mark.parametrize(
    "fen, code, family",
    [
        ("8/8/4k3/8/8/4K3/4P3/8 w - - 0 1", "P vs K", "pawn"),
        ("8/5pk1/8/8/8/8/5PK1/4R3 w - - 0 1", "R+P vs P", "rook"),
        ("8/5pk1/8/8/8/8/5PK1/R6R w - - 0 1", "2R+P vs P", "rook"),
        ("8/6k1/8/8/8/8/6K1/4Q3 w - - 0 1", "Q vs K", "bare"),
        ("8/5bk1/8/8/8/8/5NK1/8 w - - 0 1", "N vs B", "bishop-knight"),
        ("8/3r1pk1/8/8/8/8/3B1PK1/8 w - - 0 1", "R+P vs B+P", "rook-minor"),
        ("8/3q1pk1/8/8/8/8/3R1PK1/8 w - - 0 1", "Q+P vs R+P", "queen-rook"),
        ("8/3q1pk1/8/8/8/8/3Q1PK1/8 w - - 0 1", "Q+P vs Q+P", "queen"),
        ("8/3q1pk1/8/8/8/8/3B1PK1/8 w - - 0 1", "Q+P vs B+P", "queen-minor"),
        ("8/3q1pk1/8/8/8/8/3RBPK1/8 w - - 0 1", "Q+P vs R+B+P", "mixed"),
        ("8/3b1pk1/8/8/8/8/3B1PK1/8 w - - 0 1", "B+P vs B+P", "bishop"),
        ("8/3n1pk1/8/8/8/8/3N1PK1/8 w - - 0 1", "N+P vs N+P", "knight"),
        ("8/3n1pk1/8/8/8/8/3BNPK1/8 w - - 0 1", "B+N+P vs N+P", "minor"),
    ],
)
def test_material_codes_and_families(fen, code, family):
    result = classify_endgame(study(fen))
    assert (result.code, result.family) == (code, family)


def test_the_stronger_side_is_named_first():
    # Black is the one with the rook; the code must still lead with it.
    result = classify_endgame(study("4k2r/8/8/8/8/8/5PPP/4K3 w - - 0 1"))
    assert result.stronger == "black"
    assert result.code.startswith("R ")


def test_level_material_leads_with_white():
    result = classify_endgame(study("4k2r/5ppp/8/8/8/8/5PPP/4K2R w - - 0 1"))
    assert result.stronger == "equal"


def test_opposite_coloured_bishops_are_recognised():
    # d2 is a dark square, d7 a light one.
    assert classify_endgame(study("8/3b1pk1/8/8/8/8/3B1PK1/8 w - - 0 1")).opposite_bishops


def test_same_coloured_bishops_are_not():
    # c2 and d7 are both light.
    assert not classify_endgame(study("8/3b1pk1/8/8/8/8/2B2PK1/8 w - - 0 1")).opposite_bishops


def test_opposite_bishops_needs_exactly_one_each():
    assert not classify_endgame(study("8/2bb1pk1/8/8/8/8/3B1PK1/8 w - - 0 1")).opposite_bishops


def test_a_game_with_no_endgame_says_so_rather_than_guessing():
    result = classify_endgame(game_from(header() + "\n1. e4 e5 *\n"))
    assert result == EndgameResult()


def test_the_result_round_trips_through_a_dict():
    original = classify_endgame(study("8/3b1pk1/8/8/8/8/3B1PK1/8 w - - 0 1"))
    assert EndgameResult.from_dict(original.to_dict()) == original


# --------------------------------------------------------------------------
# Themes the author marked
# --------------------------------------------------------------------------


def test_a_theme_tag_on_the_game_is_read():
    game = game_from(header(Theme="Zugzwang, Passed pawn") + "\n1. e4 *\n")
    found = {t.theme: t.origin for t in collect_themes(game)}
    assert found["zugzwang"] == "manual"
    assert found["passed-pawn"] == "manual"


def test_a_theme_marker_in_a_comment_is_read_with_its_ply():
    game = game_from(header() + "\n1. e4 {[%theme fork]} e5 *\n")
    tags = {t.theme: t for t in collect_themes(game)}
    assert tags["fork"].origin == "manual"
    assert tags["fork"].ply == 1


def test_a_nag_names_a_theme():
    game = game_from(header() + "\n1. e4 $22 e5 *\n")
    tags = {t.theme: t.origin for t in collect_themes(game)}
    assert tags["zugzwang"] == "nag"


def test_graded_advantage_nags_are_not_themes():
    """$14 is "White is slightly better" — true of half the positions ever
    reached, and useless as an index entry."""
    game = game_from(header() + "\n1. e4 $14 e5 $16 *\n")
    assert collect_themes(game, derive=False) == []


def test_manual_marking_outranks_a_derivation():
    pgn = header(Theme="Checkmate", Result="1-0") + "\n1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7# 1-0\n"
    tags = {t.theme: t.origin for t in collect_themes(game_from(pgn))}
    assert tags["checkmate"] == "manual"


def test_normalize_folds_spelling_variants():
    assert normalize("Back Rank Mate") == "back-rank-mate"
    assert normalize("back_rank_mate") == "back-rank-mate"
    assert normalize("  SAC ") == "sacrifice"


def test_an_uncatalogued_theme_survives_rather_than_being_dropped():
    game = game_from(header(Theme="Windmill") + "\n1. e4 *\n")
    tags = [t.theme for t in collect_themes(game, derive=False)]
    assert tags == ["windmill"]
    assert theme_name("windmill") == "Windmill"


def test_every_catalogued_theme_has_a_name_and_a_known_category():
    categories = {"tactical", "strategic", "endgame", "form"}
    for identifier, entry in THEMES.items():
        assert entry.identifier == identifier
        assert entry.name and entry.category in categories


def test_a_theme_tag_round_trips():
    tag = ThemeTag("fork", "nag", 12)
    assert ThemeTag.from_dict(tag.to_dict()) == tag
    assert tag.move_number == 6


# --------------------------------------------------------------------------
# Themes the position proves
# --------------------------------------------------------------------------


def test_checkmate_and_miniature_are_derived():
    pgn = header(Result="1-0") + "\n1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7# 1-0\n"
    tags = {t.theme for t in collect_themes(game_from(pgn))}
    assert {"checkmate", "miniature"} <= tags


def test_a_long_game_is_not_a_miniature():
    moves = " ".join(
        f"{n}. Nf3 Nf6 {n + 1}. Ng1 Ng8" for n in range(1, 60, 2)
    )
    pgn = header(Result="1-0") + f"\n{moves} 1-0\n"
    assert "miniature" not in {t.theme for t in collect_themes(game_from(pgn))}


def test_a_short_draw_is_not_a_miniature():
    pgn = header(Result="1/2-1/2") + "\n1. e4 e5 2. Nf3 Nf6 1/2-1/2\n"
    assert "miniature" not in {t.theme for t in collect_themes(game_from(pgn))}


def test_smothered_mate_is_recognised():
    pgn = (
        header(Result="0-1")
        + "\n1. e4 e5 2. Nf3 Nc6 3. Bc4 Nd4 4. Nxe5 Qg5 5. Nxf7 Qxg2 "
        "6. Rf1 Qxe4+ 7. Be2 Nf3# 0-1\n"
    )
    assert "smothered-mate" in {t.theme for t in collect_themes(game_from(pgn))}


def test_underpromotion_is_told_apart_from_promotion():
    game = Game(start_fen="8/P7/8/8/8/8/8/K6k w - - 0 1")
    queening = game_from(header() + '[SetUp "1"]\n[FEN "8/P7/8/8/8/8/8/K6k w - - 0 1"]\n\n1. a8=Q *\n')
    knighting = game_from(header() + '[SetUp "1"]\n[FEN "8/P7/8/8/8/8/8/K6k w - - 0 1"]\n\n1. a8=N *\n')
    assert "promotion" in {t.theme for t in collect_themes(queening)}
    assert "underpromotion" in {t.theme for t in collect_themes(knighting)}
    assert "underpromotion" not in {t.theme for t in collect_themes(queening)}
    del game


def test_opposite_side_castling_is_derived():
    pgn = (
        header()
        + "\n1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6 6. Be3 e6 "
        "7. Qd2 Be7 8. O-O-O O-O *\n"
    )
    assert "opposite-castling" in {t.theme for t in collect_themes(game_from(pgn))}


def test_same_side_castling_is_not():
    pgn = header() + "\n1. e4 e5 2. Nf3 Nf6 3. Bc4 Bc5 4. O-O O-O *\n"
    assert "opposite-castling" not in {t.theme for t in collect_themes(game_from(pgn))}


def test_en_passant_is_derived():
    pgn = header() + "\n1. e4 Nf6 2. e5 d5 3. exd6 *\n"
    assert "en-passant" in {t.theme for t in collect_themes(game_from(pgn))}


def test_an_ordinary_pawn_capture_is_not_en_passant():
    pgn = header() + "\n1. e4 d5 2. exd5 *\n"
    assert "en-passant" not in {t.theme for t in collect_themes(game_from(pgn))}


def test_a_discovered_check_is_told_from_a_direct_one():
    # The bishop on b5 gives check when the knight steps aside.
    setup = '[SetUp "1"]\n[FEN "4k3/8/8/1B6/8/4N3/8/4K3 w - - 0 1"]\n'
    discovered = game_from(header() + setup + "\n1. Nd5+ *\n")
    assert "discovered-check" in {t.theme for t in collect_themes(discovered)}

    direct = game_from(header() + '[SetUp "1"]\n[FEN "4k3/8/8/8/8/8/8/R3K3 w Q - 0 1"]\n\n1. Ra8+ *\n')
    assert "discovered-check" not in {t.theme for t in collect_themes(direct)}


def test_derivation_can_be_switched_off():
    pgn = header(Result="1-0") + "\n1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7# 1-0\n"
    assert collect_themes(game_from(pgn), derive=False) == []


def test_themes_come_back_in_a_stable_order():
    pgn = header(Theme="Fork, Pin, Zugzwang", Result="1-0") + "\n1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7# 1-0\n"
    game = game_from(pgn)
    assert collect_themes(game) == collect_themes(game)
    assert [t.theme for t in collect_themes(game)] == sorted(
        t.theme for t in collect_themes(game)
    )


@pytest.mark.parametrize("fen, move, expected, absent", [
    ("6k1/5ppp/8/8/8/8/8/R6K w - - 0 1", "1. Ra8#", "back-rank-mate", "discovered-check"),
    # The same mate with nothing in front of the king is technique, not a motif.
    ("6k1/8/6K1/8/8/8/8/R7 w - - 0 1", "1. Ra8#", "checkmate", "back-rank-mate"),
    ("r5k1/8/8/8/8/8/5PPP/6K1 b - - 0 1", "1... Ra1#", "back-rank-mate", "smothered-mate"),
    # Knight moves off the file: rook and knight both give check.
    ("4k3/8/8/8/4N3/8/8/4R2K w - - 0 1", "1. Nf6+", "double-check", "checkmate"),
])
def test_mates_and_checks_are_named(fen, move, expected, absent):
    game = game_from(header(SetUp="1", FEN=fen) + f"\n{move} *\n")
    tags = {tag.theme for tag in collect_themes(game)}
    assert expected in tags and absent not in tags


@pytest.mark.parametrize("fen, move, walled", [
    ("7k/6pp/8/8/8/8/8/R6K w - - 0 1", "1. Ra8#", True),  # in the corner
    ("k7/pp6/8/8/8/8/8/K6R w - - 0 1", "1. Rh8#", True),
    ("6r1/8/8/8/8/k7/P7/K7 b - - 0 1", "1... Rg1#", False),  # b2 is guarded, not walled
    ("6k1/5p1p/7B/8/8/8/8/R6K w - - 0 1", "1. Ra8#", False),  # so is g7
])
def test_a_back_rank_mate_needs_the_whole_wall(fen, move, walled):
    game = game_from(header(SetUp="1", FEN=fen) + f"\n{move} *\n")
    tags = {tag.theme for tag in collect_themes(game)}
    assert "checkmate" in tags
    assert ("back-rank-mate" in tags) is walled


@pytest.mark.parametrize("move, result, stalemate", [
    ("1. Qb6", "1/2-1/2", True), ("1. Qb5", "1/2-1/2", False),
])
def test_stalemate_is_the_last_position_not_the_result(move, result, stalemate):
    fen = "k7/8/8/2Q5/8/8/8/K7 w - - 0 1"
    game = game_from(header(SetUp="1", FEN=fen, Result=result) + f"\n{move} {result}\n")
    found = [tag for tag in collect_themes(game) if tag.theme == "stalemate"]
    assert [tag.ply for tag in found] == ([1] if stalemate else [])


@pytest.mark.parametrize("plies, short", [(MINIATURE_MOVES * 2, True), (MINIATURE_MOVES * 2 + 1, False)])
def test_a_miniature_has_an_exact_limit(plies, short):
    shuffle = ["Nf3", "Nf6", "Ng1", "Ng8"]
    game = game_from(header(Result="1-0") + "\n" + " ".join(
        shuffle[ply % 4] for ply in range(plies)) + " 1-0\n")
    assert game.ply_count == plies
    assert ("miniature" in {tag.theme for tag in collect_themes(game)}) is short
