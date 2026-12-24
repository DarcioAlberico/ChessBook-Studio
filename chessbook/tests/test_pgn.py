"""Tests for sigil_chess.core.pgn and sigil_chess.core.game."""

from __future__ import annotations

import io
from itertools import pairwise
from pathlib import Path

import pytest

from sigil_chess.core.game import Game, Move, SourceRef
from sigil_chess.core.pgn import (
    clean_comment,
    comment_paragraphs,
    decode_caret_codes,
    detect_encoding,
    game_to_pgn,
    iter_games,
    parse_pgn_text,
    read_pgn_file,
)

CORPUS = Path(__file__).parent / "corpus" / "pgn"


def corpus(name: str) -> Path:
    return CORPUS / name


def first_game(text: str) -> Game:
    report = parse_pgn_text(text)
    assert report.games, report.issues
    return report.games[0]


# --------------------------------------------------------------------------
# The corpus as a whole
# --------------------------------------------------------------------------


def test_corpus_exists():
    files = sorted(CORPUS.glob("*.pgn"))
    assert len(files) >= 15, "the pathological corpus is missing files"


@pytest.mark.parametrize("path", sorted(CORPUS.glob("*.pgn")), ids=lambda p: p.name)
def test_every_corpus_file_parses_without_raising(path):
    # SPEC acceptance: a malformed game must never abort the file.
    report = read_pgn_file(str(path))
    assert isinstance(report.games, list)


def test_only_the_deliberately_broken_file_reports_errors():
    broken = set()
    for path in sorted(CORPUS.glob("*.pgn")):
        report = read_pgn_file(str(path))
        if report.errors:
            broken.add(path.name)
    assert broken == {"06_illegal_move.pgn"}


# --------------------------------------------------------------------------
# Headers and structure
# --------------------------------------------------------------------------


def test_simple_game_headers_and_moves():
    game = read_pgn_file(str(corpus("01_simple.pgn"))).games[0]
    assert game.white == "Carlsen, Magnus"
    assert game.black == "Caruana, Fabiano"
    assert game.elo("white") == "2882"
    assert game.elo("black") == "2820"
    assert game.eco == "C67"
    assert game.result == "1-0"
    assert game.ply_count == 16
    assert game.moves[0].san == "e4"
    assert game.moves[0].ply == 1
    assert game.moves[0].move_number == 1
    assert game.moves[0].is_white


def test_elo_placeholders_are_treated_as_absent():
    game = first_game('[WhiteElo "?"]\n[BlackElo "0"]\n[Result "*"]\n\n1. e4 *')
    assert game.elo("white") == ""
    assert game.elo("black") == ""


def test_every_move_carries_the_position_after_it():
    game = read_pgn_file(str(corpus("01_simple.pgn"))).games[0]
    for move in game.moves:
        assert move.fen_after
        assert len(move.fen_after.split()) == 6
    assert game.moves[0].fen_after.startswith(
        "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b"
    )


def test_uci_is_recorded():
    game = read_pgn_file(str(corpus("01_simple.pgn"))).games[0]
    assert game.moves[0].uci == "e2e4"
    assert game.moves[3].uci == "b8c6"


def test_multiple_games_in_one_file():
    report = read_pgn_file(str(corpus("05_multiple_games.pgn")))
    assert report.game_count == 3
    assert [g.event for g in report.games] == ["Game One", "Game Two", "Game Three"]
    assert [g.source.game_index for g in report.games] == [0, 1, 2]


def test_headers_only_game_yields_no_moves():
    game = read_pgn_file(str(corpus("09_no_moves.pgn"))).games[0]
    assert game.ply_count == 0
    assert game.event == "Headers Only"


# --------------------------------------------------------------------------
# Variations
# --------------------------------------------------------------------------


def test_nested_variations_are_preserved():
    game = read_pgn_file(str(corpus("02_nested_variations.pgn"))).games[0]
    first = game.moves[0]
    assert first.san == "e4"
    assert first.variations

    alternative = first.variations[0]
    assert alternative[0].san == "d4"
    assert alternative[1].san == "d5"
    # 1... Nf6 is an alternative to 1... d5, nested one level deeper.
    assert alternative[1].variations[0][0].san == "Nf6"


def test_variation_depth_from_walk():
    game = read_pgn_file(str(corpus("02_nested_variations.pgn"))).games[0]
    depths = {depth for _, depth in game.walk()}
    assert max(depths) >= 3, "the corpus file nests at least three deep"
    assert min(depths) == 0


def test_variation_branches_from_the_position_before_the_move():
    game = first_game('[Result "*"]\n\n1. e4 (1. d4 d5) 1... c5 *')
    main = game.moves[0]
    alternative = main.variations[0][0]
    # Both are White's first move, so both are ply 1.
    assert main.ply == 1
    assert alternative.ply == 1
    assert alternative.san == "d4"
    assert alternative.fen_after.startswith("rnbqkbnr/pppppppp/8/8/3P4")


def test_all_moves_visits_variations_too():
    game = first_game('[Result "*"]\n\n1. e4 (1. d4 d5) 1... c5 *')
    assert [m.san for m in game.all_moves()] == ["e4", "d4", "d5", "c5"]


# --------------------------------------------------------------------------
# Comments, NAGs and markers
# --------------------------------------------------------------------------


def test_nags_are_sorted_for_determinism():
    game = read_pgn_file(str(corpus("03_comments_and_nags.pgn"))).games[0]
    nc6 = next(m for m in game.moves if m.san == "Nc6")
    assert nc6.nags == [1, 16]  # sorted, not set order


def test_inline_suffix_becomes_a_nag():
    game = first_game('[Result "*"]\n\n1. e4! e5?! 2. Nf3!? *')
    assert game.moves[0].nags == [1]
    assert game.moves[1].nags == [6]
    assert game.moves[2].nags == [5]


def test_eval_and_clock_markers_are_extracted_from_the_comment():
    game = read_pgn_file(str(corpus("03_comments_and_nags.pgn"))).games[0]
    e4 = game.moves[0]
    assert e4.annotations.evaluation == "0.24"
    assert e4.annotations.clock == "0:29:12"
    # The prose is left clean, with the markers removed.
    assert e4.comment_after == "A strong start."


def test_arrow_and_highlight_markers_are_extracted():
    game = read_pgn_file(str(corpus("03_comments_and_nags.pgn"))).games[0]
    nc6 = next(m for m in game.moves if m.san == "Nc6")
    assert nc6.annotations.arrows == ["Ge2e4", "Rd1d8"]
    assert nc6.annotations.highlights == ["Rd5", "Gf6"]
    assert nc6.comment_after == "With counterplay."


def test_diagram_marker_is_recognised():
    game = read_pgn_file(str(corpus("03_comments_and_nags.pgn"))).games[0]
    e5 = game.moves[1]
    assert e5.diagram is not None
    assert e5.diagram.origin == "pgn"
    assert e5.comment_after == "Diagram here."
    assert len(game.find_diagrams()) == 1


def test_unknown_markers_are_kept_in_extra():
    game = first_game('[Result "*"]\n\n1. e4 {[%depth 22] [%custom hello] Note.} *')
    notes = game.moves[0].annotations
    assert notes.extra == {"depth": "22", "custom": "hello"}
    assert game.moves[0].comment_after == "Note."


def test_game_level_comment_before_the_first_move():
    game = read_pgn_file(str(corpus("03_comments_and_nags.pgn"))).games[0]
    assert game.comment_before == "A game with every kind of annotation."


def test_variation_starting_comment():
    game = read_pgn_file(str(corpus("03_comments_and_nags.pgn"))).games[0]
    nf3 = next(m for m in game.moves if m.san == "Nf3")
    f4 = nf3.variations[0][0]
    assert f4.comment_after == "The King's Gambit; sharp."


def test_semicolon_comments_do_not_break_parsing():
    report = read_pgn_file(str(corpus("08_semicolon_comments.pgn")))
    assert report.ok
    assert [m.san for m in report.games[0].moves] == ["e4", "e5", "Nf3"]


def test_clean_comment_collapses_source_line_wrapping():
    assert clean_comment("a\n  b\tc  ") == "a b c"
    assert clean_comment(None) == ""


def test_clean_comment_keeps_a_blank_line_as_a_paragraph_break():
    # One break is the file's wrapping; a blank line is the annotator's.
    assert clean_comment("Оглавление\n\n\n  Полный курс\n  обучения  \n\nСерия\n") == (
        "Оглавление\n\nПолный курс обучения\n\nСерия"
    )
    assert clean_comment("x\r\n\r\ny") == "x\n\ny"
    assert clean_comment("\n\n  \n") == ""
    assert comment_paragraphs("a\n\nb") == ["a", "b"]
    assert comment_paragraphs("") == []


def test_paragraph_breaks_survive_a_pgn_round_trip():
    pgn = (
        '[Event "?"]\n[White "?"]\n[Black "?"]\n[Result "*"]\n\n'
        "{First.\n\nSecond.} 1. e4 {Third.\n\nFourth.} *\n"
    )
    game = parse_pgn_text(pgn).games[0]
    assert game.comment_before == "First.\n\nSecond."
    assert game.moves[0].comment_after == "Third.\n\nFourth."
    again = parse_pgn_text(game_to_pgn(game)).games[0]
    assert again.comment_before == "First.\n\nSecond."
    assert again.moves[0].comment_after == "Third.\n\nFourth."


# Chess Assistant writes every byte it cannot put in a comment as ``^`` plus
# the byte's decimal value. A Yusupov course exported that way had 40,000
# ``^13 ^10`` line breaks and every dash, quotation mark and figurine in its
# prose spelled out as numbers.


def test_caret_codes_line_breaks_become_whitespace():
    assert decode_caret_codes("Оглавление^13 ^10 ^13 ^10 Полный курс") == (
        "Оглавление\n\nПолный курс"
    )
    assert decode_caret_codes("a^13 b^10 c^09 d") == "a\nb\nc d"


def test_caret_codes_three_digits_are_not_read_as_a_line_break_plus_a_digit():
    # ``^133`` is an ellipsis, not ``^13`` followed by ``3``.
    assert decode_caret_codes("и^133 №") == "и…№"


def test_caret_codes_punctuation_comes_back_as_cp1251_characters():
    assert decode_caret_codes("линии ^171 b^187 . ^151  и^149  ^133") == (
        "линии «b». — и• …"
    )
    assert decode_caret_codes("^94 - ^125 ^183 ^183 ^177") == "^- }··±"


def test_caret_codes_figurines_become_piece_letters():
    assert decode_caret_codes("1...^165 :h2+ 23. ^162 :h2 ^164 c:d5") == (
        "1...Q:h2+ 23. K:h2 Nc:d5"
    )
    assert decode_caret_codes("^166 fd8 ^163 d1#") == "Rfd8 Bd1#"


def test_caret_codes_unknown_symbol_font_glyphs_and_controls_are_dropped():
    # ``^157`` decodes as the Macedonian letter ќ; it is an evaluation glyph
    # in the Chess Assistant font and would be nonsense in Russian prose.
    assert decode_caret_codes("!!^157 }{x^00 y^27 z") == "!!}{xyz"


def test_caret_codes_leave_ordinary_text_alone():
    assert decode_caret_codes("2^3 = 8") == "2^3 = 8"
    assert decode_caret_codes("no caret") == "no caret"


def test_caret_codes_are_decoded_inside_comments_and_headers():
    pgn = (
        '[Event "^171 Кубок^187 "]\n[White "?"]\n[Black "?"]\n[Result "*"]\n\n'
        "{Оглавление^13 ^10 ^13 ^10 ^149  Серия} 1. e4 {[%t Shrt] ^165 d7^13 ^10 } *\n"
    )
    report = parse_pgn_text(pgn)
    game = report.games[0]
    assert game.headers["Event"] == "«Кубок»"
    assert game.comment_before == "Оглавление\n\n• Серия"
    assert game.moves[0].comment_after == "Qd7"


# --------------------------------------------------------------------------
# Positions and studies
# --------------------------------------------------------------------------


def test_game_from_a_set_up_position():
    game = read_pgn_file(str(corpus("04_from_position.pgn"))).games[0]
    assert game.is_from_position
    assert game.start_fen == "7K/8/k1P5/7p/8/8/8/8 w - - 0 1"
    assert game.moves[0].san == "Kg7"
    # A study starting at move 1 keeps its numbering.
    assert game.moves[0].move_number == 1


def test_fen_without_setup_tag_warns():
    report = read_pgn_file(str(corpus("15_fen_without_setup.pgn")))
    assert report.ok  # a warning, not an error
    assert any(i.code == "pgn.setup_missing" for i in report.warnings)


def test_standard_start_position_is_not_recorded_as_a_setup():
    game = first_game(
        '[FEN "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"]\n'
        '[SetUp "1"]\n[Result "*"]\n\n1. e4 *'
    )
    assert not game.is_from_position
    assert game.start_fen is None


def test_move_numbering_from_a_midgame_position():
    game = first_game(
        '[SetUp "1"]\n[FEN "4k3/8/8/8/8/8/8/4K3 b - - 0 20"]\n[Result "*"]\n\n20... Kd8 *'
    )
    move = game.moves[0]
    assert move.move_number == 20
    assert not move.is_white
    assert move.number_prefix(force=True) == "20..."
    assert move.number_prefix() == ""


# --------------------------------------------------------------------------
# Error recovery
# --------------------------------------------------------------------------


def test_illegal_move_is_reported_but_the_game_survives():
    report = read_pgn_file(str(corpus("06_illegal_move.pgn")))
    assert report.game_count == 1
    assert not report.ok
    assert any(i.code == "pgn.illegal_move" for i in report.errors)
    # Everything before the bad move is still there.
    assert [m.san for m in report.games[0].moves][:3] == ["e4", "e5", "Nf3"]


def test_one_bad_game_does_not_lose_the_others():
    text = (
        '[Event "Good One"]\n[Result "1-0"]\n\n1. e4 e5 1-0\n\n'
        '[Event "Bad One"]\n[Result "*"]\n\n1. e4 Qz9 *\n\n'
        '[Event "Good Two"]\n[Result "0-1"]\n\n1. d4 d5 0-1\n'
    )
    report = parse_pgn_text(text)
    assert report.game_count == 3
    assert [g.event for g in report.games] == ["Good One", "Bad One", "Good Two"]
    assert any(i.code == "pgn.unparsed_token" for i in report.issues)


def test_silently_dropped_tokens_are_reported():
    # python-chess discards movetext it cannot read without saying anything:
    # this parses to e4, Nf6 with Qz9 gone. A book must be told.
    report = parse_pgn_text('[Result "*"]\n\n1. e4 Qz9 Nf6 *')
    warnings = [i for i in report.warnings if i.code == "pgn.unparsed_token"]
    assert warnings
    assert "Qz9" in warnings[0].message


def test_dropped_token_mid_game_is_reported():
    report = parse_pgn_text('[Result "*"]\n\n1. e4 e5 2. Nf3 Zzz Bc5 *')
    assert any("Zzz" in i.message for i in report.warnings)


def test_editorial_comments_with_stray_braces_do_not_report_prose_as_moves():
    text = (
        '[Event "Prefácio"]\n[Result "*"]\n\n'
        "{Texto editorial como {este} pode continuar como prosa, não como "
        "lance.} 1. e4 e5 *"
    )
    report = parse_pgn_text(text)
    assert not [
        issue for issue in report.issues
        if issue.code == "pgn.unparsed_token" and "como" in issue.message
    ]


def test_clean_games_produce_no_token_warnings():
    for name in ("01_simple.pgn", "02_nested_variations.pgn", "04_from_position.pgn"):
        report = read_pgn_file(str(corpus(name)))
        assert not [i for i in report.issues if i.code == "pgn.unparsed_token"], name


def test_annotation_symbols_in_movetext_are_not_flagged_as_lost_moves():
    report = parse_pgn_text('[Result "*"]\n\n1. e4 e5 2. Nf3 += 2... Nc6 !? *')
    assert not [i for i in report.issues if i.code == "pgn.unparsed_token"]


def test_unrecognised_result_warns():
    report = read_pgn_file(str(corpus("10_result_mismatch.pgn")))
    assert report.ok
    assert any(i.code == "pgn.bad_result" for i in report.warnings)


def test_empty_input_warns_rather_than_failing():
    report = parse_pgn_text("")
    assert report.game_count == 0
    assert any(i.code == "pgn.no_games" for i in report.issues)


def test_garbage_input_does_not_raise():
    report = parse_pgn_text("this is not a pgn file at all {{{ ][")
    assert isinstance(report.games, list)


def test_null_moves_are_handled():
    report = read_pgn_file(str(corpus("07_null_moves.pgn")))
    assert report.game_count == 1
    sans = [m.san for m in report.games[0].all_moves()]
    assert "--" in sans


# --------------------------------------------------------------------------
# Encoding
# --------------------------------------------------------------------------


def test_detect_utf8():
    assert detect_encoding('[Event "Ação"]'.encode()) == "utf-8"


def test_detect_utf8_bom():
    assert detect_encoding('﻿[Event "x"]'.encode("utf-8-sig")) == "utf-8-sig"


def test_detect_utf16():
    assert detect_encoding('[Event "x"]'.encode("utf-16")) == "utf-16"


def test_detect_eight_bit_falls_back():
    assert detect_encoding('[White "Mecking, Henrique é"]'.encode("cp1252")) != "utf-8"


def test_detect_windows_1251_without_optional_detector():
    payload = '[White "Юсупов"]\n{Обучение шахматам}'.encode("cp1251")
    assert detect_encoding(payload) == "cp1251"


def test_latin1_player_names_survive():
    report = read_pgn_file(str(corpus("12_latin1.pgn")))
    assert report.encoding == "cp1252"
    assert report.games[0].site == "São Paulo"
    assert "São Paulo" in report.games[0].event


def test_bom_file_parses_and_keeps_accents():
    report = read_pgn_file(str(corpus("13_utf8_bom.pgn")))
    assert report.encoding == "utf-8-sig"
    assert report.games[0].headers["White"] == "Łukasz"


def test_ascii_only_file_is_read_as_utf8():
    report = read_pgn_file(str(corpus("01_simple.pgn")))
    assert report.encoding == "utf-8"


# --------------------------------------------------------------------------
# Streaming
# --------------------------------------------------------------------------


def test_iter_games_streams_without_building_a_list():
    with open(corpus("14_many_games.pgn"), encoding="utf-8") as handle:
        stream = iter_games(handle)
        first = next(stream)
        assert first.event == "Bulk 0"
        # The rest are still unread at this point.
        assert sum(1 for _ in stream) == 499


def test_iter_games_on_an_empty_stream():
    assert list(iter_games(io.StringIO(""))) == []


def test_bulk_file_parses_completely():
    report = read_pgn_file(str(corpus("14_many_games.pgn")))
    assert report.game_count == 500
    assert report.ok


# --------------------------------------------------------------------------
# Writing
# --------------------------------------------------------------------------


def test_round_trip_a_simple_game():
    original = read_pgn_file(str(corpus("01_simple.pgn"))).games[0]
    reparsed = first_game(game_to_pgn(original))
    assert [m.san for m in reparsed.moves] == [m.san for m in original.moves]
    assert reparsed.result == original.result
    assert reparsed.white == original.white


def test_round_trip_preserves_variations():
    original = read_pgn_file(str(corpus("02_nested_variations.pgn"))).games[0]
    reparsed = first_game(game_to_pgn(original))
    assert [m.san for m in reparsed.all_moves()] == [
        m.san for m in original.all_moves()
    ]


def test_round_trip_preserves_nags_comments_and_markers():
    original = read_pgn_file(str(corpus("03_comments_and_nags.pgn"))).games[0]
    reparsed = first_game(game_to_pgn(original))

    e4_before, e4_after = original.moves[0], reparsed.moves[0]
    assert e4_after.nags == e4_before.nags
    assert e4_after.comment_after == e4_before.comment_after
    assert e4_after.annotations.evaluation == e4_before.annotations.evaluation
    assert e4_after.annotations.clock == e4_before.annotations.clock

    assert reparsed.moves[1].diagram is not None
    nc6 = next(m for m in reparsed.moves if m.san == "Nc6")
    assert nc6.annotations.arrows == ["Ge2e4", "Rd1d8"]


def test_round_trip_preserves_a_set_up_position():
    original = read_pgn_file(str(corpus("04_from_position.pgn"))).games[0]
    text = game_to_pgn(original)
    assert '[FEN "7K/8/k1P5/7p/8/8/8/8 w - - 0 1"]' in text
    reparsed = first_game(text)
    assert reparsed.start_fen == original.start_fen
    assert [m.san for m in reparsed.moves] == [m.san for m in original.moves]


def test_writing_is_deterministic():
    game = read_pgn_file(str(corpus("03_comments_and_nags.pgn"))).games[0]
    assert game_to_pgn(game) == game_to_pgn(game)


def test_seven_tag_roster_comes_first_and_is_completed():
    text = game_to_pgn(Game(headers={"White": "A"}, result="*"))
    lines = [line for line in text.splitlines() if line.startswith("[")]
    assert lines[0].startswith("[Event ")
    assert lines[6].startswith("[Result ")
    assert '[Date "????.??.??"]' in text


def test_extra_headers_are_sorted():
    game = Game(headers={"Zebra": "z", "Annotator": "a", "White": "W"}, result="*")
    text = game_to_pgn(game)
    assert text.index('[Annotator "a"]') < text.index('[Zebra "z"]')


def test_quotes_in_header_values_are_escaped():
    text = game_to_pgn(Game(headers={"Event": 'The "Big" Open'}, result="*"))
    assert '[Event "The \\"Big\\" Open"]' in text


def test_movetext_wraps_without_splitting_tokens():
    game = read_pgn_file(str(corpus("01_simple.pgn"))).games[0]
    for line in game_to_pgn(game, wrap=40).splitlines():
        assert len(line) <= 60, line


# --------------------------------------------------------------------------
# The model itself
# --------------------------------------------------------------------------


def test_game_serializes_and_restores():
    original = read_pgn_file(str(corpus("03_comments_and_nags.pgn"))).games[0]
    restored = Game.from_dict(original.to_dict())
    assert [m.san for m in restored.all_moves()] == [
        m.san for m in original.all_moves()
    ]
    assert restored.moves[0].annotations.evaluation == "0.24"
    assert restored.moves[1].diagram is not None
    assert restored.headers == original.headers


def test_serialization_omits_empty_fields():
    payload = Move(san="e4", uci="e2e4", ply=1).to_dict()
    assert set(payload) == {"san", "uci", "fen_after", "ply"}


def test_source_ref_round_trip():
    ref = SourceRef(path="a.pgn", game_index=3, line_number=12)
    assert SourceRef.from_dict(ref.to_dict()) == ref


def test_crlf_headers_do_not_look_like_movetext():
    """The line endings Windows chess software writes.

    The sweep for dropped moves lifts the tag pairs out first. With ``$`` in
    multiline mode that only worked on LF files: on CRLF every tag pair fell
    through and a clean import reported dozens of warnings about ``[Event`` not
    being a move. The check that exists to notice a *missing* move was crying
    wolf on every second file it saw.
    """
    body = (
        '[Event "Test"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "1-0"]\n\n'
        "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 1-0\n"
    )
    lf = parse_pgn_text(body)
    crlf = parse_pgn_text(body.replace("\n", "\r\n"))

    assert [i.code for i in lf.issues] == []
    assert [i.code for i in crlf.issues] == []
    assert len(crlf.games) == len(lf.games) == 1
    assert [m.san for m in crlf.games[0].moves] == [m.san for m in lf.games[0].moves]


def test_a_dropped_move_is_still_caught_on_a_crlf_file():
    """Fixing the false alarm must not have switched the alarm off."""
    body = (
        '[Event "Test"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n\n'
        "1. e4 Qz9 Nf6 *\n"
    ).replace("\n", "\r\n")
    report = parse_pgn_text(body)
    assert any(i.code == "pgn.unparsed_token" for i in report.issues)
    assert any("Qz9" in i.message for i in report.issues)


def test_a_diagram_asked_for_before_the_first_move_is_kept():
    """``{[#]}`` in the opening comment is how a book says "print this".

    It used to be noted, warned about, and dropped: the warning promised the
    diagram "will be placed at the starting position" and nothing could place
    it, because a diagram could only hang off a move. A real annotated book
    turned up asking for it thirty times, so thirty diagrams its author asked
    for were never drawn.
    """
    body = (
        '[Event "Test"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n'
        '[FEN "8/8/4k3/8/8/4K3/4P3/8 w - - 0 1"]\n[SetUp "1"]\n\n'
        "{[#] White to play.} 1. Ke4 Kd6 *\n"
    )
    report = parse_pgn_text(body)
    game = report.games[0]

    assert game.start_diagram is True
    assert game.comment_before == "White to play."
    # And nothing to warn about any more, because the promise is now kept.
    assert [i.code for i in report.issues] == []


def test_a_fen_header_automatically_requests_the_starting_diagram():
    """A setup position is the first figure, even without a ``{[#]}`` marker."""
    body = (
        '[Event "Test"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n'
        '[FEN "8/8/4k3/8/8/8/4P3/4K3 w - - 0 1"]\n'
        '[SetUp "1"]\n\n1. e4 Kd6 *\n'
    )
    game = parse_pgn_text(body).games[0]

    assert game.start_fen is not None
    assert game.start_diagram is True


def test_the_request_survives_a_round_trip():
    """Writing the prose without it would lose the author's instruction."""
    body = (
        '[Event "Test"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n'
        '[FEN "8/8/4k3/8/8/4K3/4P3/8 w - - 0 1"]\n[SetUp "1"]\n\n'
        "{[#] White to play.} 1. Ke4 Kd6 *\n"
    )
    once = parse_pgn_text(body).games[0]
    twice = parse_pgn_text(game_to_pgn(once)).games[0]
    assert twice.start_diagram is True
    assert twice.comment_before == "White to play."


def test_a_game_that_did_not_ask_does_not_get_one():
    body = (
        '[Event "Test"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n\n'
        "{An ordinary note.} 1. e4 e5 *\n"
    )
    game = parse_pgn_text(body).games[0]
    assert game.start_diagram is False
    assert "[#]" not in game_to_pgn(game)


def test_a_file_with_only_carriage_returns_still_has_games():
    """Classic-Mac line endings, which real chess software still writes.

    PGN is line-oriented: the blank line between the tag pairs and the movetext
    is structural. ``bytes.decode`` has no notion of universal newlines -- that
    belongs to text-mode file objects -- so a file written with bare carriage
    returns arrived as one enormous line and parsed to **zero games** while
    reporting hundreds of warnings about tokens that were really its headers.

    An 880 KB opening book turned up like this: 5,000 lone ``\r`` and not one
    ``\n``.
    """
    body = (
        '[Event "Test"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "1-0"]\n\n'
        "1. e4 e5 2. Nf3 Nc6 1-0\n"
    )
    lf = parse_pgn_text(body)
    cr = parse_pgn_text(body.replace("\n", "\r"))

    assert len(cr.games) == len(lf.games) == 1
    assert [m.san for m in cr.games[0].moves] == [m.san for m in lf.games[0].moves]
    assert [i.code for i in cr.issues] == []


def test_the_three_line_endings_all_read_the_same():
    body = (
        '[Event "Test"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n\n'
        "1. d4 {a note} d5 (1... Nf6 2. c4) 2. c4 *\n"
    )
    readings = [
        parse_pgn_text(body),
        parse_pgn_text(body.replace("\n", "\r\n")),
        parse_pgn_text(body.replace("\n", "\r")),
    ]
    for report in readings:
        assert len(report.games) == 1
        assert [i.code for i in report.issues] == []
        game = report.games[0]
        assert [m.san for m in game.moves] == ["d4", "d5", "c4"]
        assert game.moves[0].comment_after == "a note"
        assert game.moves[1].variations[0][0].san == "Nf6"


def test_a_pgn_escape_line_is_not_read_as_movetext():
    """``%`` in the first column is the standard's escape mechanism.

    An Everyman opening book opens with
    ``% BOOKTITLE = The Sicilian Dragon Move By Move``, and the sweep for
    dropped moves reported its seven words as seven dropped moves.
    """
    body = (
        "% BOOKTITLE = The Sicilian Dragon Move By Move\n"
        '[Event "Test"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n\n'
        "1. e4 c5 *\n"
    )
    report = parse_pgn_text(body)
    assert len(report.games) == 1
    assert [i.code for i in report.issues] == []


def test_the_escape_line_only_counts_in_the_first_column():
    """A percent inside movetext is still something to report."""
    body = (
        '[Event "Test"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n\n'
        "1. e4 % c5 *\n"
    )
    report = parse_pgn_text(body)
    assert any(i.code == "pgn.unparsed_token" for i in report.issues)


def test_the_written_movetext_numbers_every_move_that_needs_it():
    """After a comment or a variation Black's move has to say which one it is."""
    movetext = (
        "{Start} 1.e4 {best} 1...e5 2.Nf3 (2.f4 exf4 ) 2...Nc6 $1 "
        "({or} 2...d6 3.d4 ) 3.Bb5 a6 *"
    )
    game = parse_pgn_text(movetext).games[0]
    written = game_to_pgn(game, wrap=500).split("\n\n", 1)[1].strip()
    assert written.replace(" )", ")") == movetext.replace(" )", ")")


@pytest.mark.parametrize("width", [20, 21, 22, 23, 80])
def test_lines_are_filled_up_to_the_width(width):
    game = parse_pgn_text("1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 *").games[0]
    lines = game_to_pgn(game, wrap=width).split("\n\n", 1)[1].strip().split("\n")
    assert all(len(line) <= width for line in lines)
    for line, following in pairwise(lines):
        assert len(line) + 1 + len(following.split()[0]) > width


@pytest.mark.parametrize("second", [
    "1. e4 e5 2. Ke3 *",
    '[FEN "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"]\n\n1. e4 *',
    '[Result "won"]\n\n1. e4 *',
])
def test_a_problem_names_the_game_it_is_in(second):
    if not second.startswith("["):
        second = '[White "B"]\n\n' + second
    report = parse_pgn_text(f'[White "A"]\n\n1. d4 *\n\n{second}\n')
    assert report.issues
    assert all(issue.message.startswith("Game 2") for issue in report.issues)
