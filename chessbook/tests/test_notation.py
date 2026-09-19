"""Tests for sigil_chess.core.nag and sigil_chess.core.san."""

from __future__ import annotations

import pytest

from sigil_chess.core.nag import (
    format_nags,
    is_move_assessment,
    is_position_assessment,
    known_nags,
    nag,
    nags_from_suffix,
    split_suffix,
    suffix_from_nags,
    symbol,
)
from sigil_chess.core.san import (
    FIGURINES,
    PIECE_LETTERS,
    detect_language,
    language_names,
    parse_san,
    to_english,
    to_figurine,
    translate_san,
)

# --------------------------------------------------------------------------
# NAGs
# --------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("code", "expected"),
    [
        (1, "!"),
        (2, "?"),
        (3, "‼"),
        (4, "⁇"),
        (5, "⁉"),
        (6, "⁈"),
        (10, "="),
        (13, "∞"),
        (14, "⩲"),
        (15, "⩱"),
        (16, "±"),
        (17, "∓"),
        (18, "+−"),
        (19, "−+"),
        (22, "⊙"),
        (36, "→"),
        (40, "↑"),
        (132, "⇆"),
        (140, "∆"),
        (146, "N"),
    ],
)
def test_unicode_symbols(code, expected):
    assert symbol(code) == expected


@pytest.mark.parametrize(
    ("code", "expected"),
    [(14, "+/="), (15, "=/+"), (16, "+/-"), (17, "-/+"), (18, "+-"), (19, "-+")],
)
def test_ascii_symbols(code, expected):
    assert symbol(code, "ascii") == expected


def test_pgn_style_round_trips_the_code():
    assert symbol(14, "pgn") == "$14"


def test_unknown_code_falls_back_to_pgn_form():
    assert symbol(200) == "$200"
    assert nag(200) is None


def test_symbols_without_unicode_use_the_ascii_fallback():
    # Compensation has no Unicode code point, so it must not invent one.
    entry = nag(44)
    assert entry is not None
    assert entry.needs_glyph
    assert entry.unicode == ""
    assert symbol(44) == "=/inf"


def test_time_trouble_also_needs_a_glyph():
    assert nag(138).needs_glyph


def test_white_and_black_pairs_are_both_present():
    assert nag(14).description == "White has a slight advantage"
    assert nag(15).description == "Black has a slight advantage"


def test_table_covers_the_standard_range():
    table = known_nags()
    missing = [c for c in range(0, 140) if c not in table]
    assert missing == []
    assert 146 in table


def test_kinds():
    assert is_move_assessment(1)
    assert not is_position_assessment(1)
    assert is_position_assessment(14)
    assert not is_move_assessment(14)


def test_format_nags_puts_move_assessment_first():
    assert format_nags([14, 1]) == "!⩲"


def test_format_nags_drops_symbolless_codes():
    # $24 has a description but no printed symbol.
    assert format_nags([24, 1]) == "!"


def test_format_nags_keeps_unknown_codes_visible():
    assert format_nags([200]) == "$200"


@pytest.mark.parametrize(
    ("suffix", "codes"),
    [("!", [1]), ("?", [2]), ("!!", [3]), ("??", [4]), ("!?", [5]), ("?!", [6])],
)
def test_suffix_round_trip(suffix, codes):
    assert nags_from_suffix(suffix) == codes
    assert suffix_from_nags(codes) == suffix


def test_suffix_longest_match_wins():
    assert nags_from_suffix("!!") == [3]
    assert nags_from_suffix("!?") == [5]


def test_unrecognised_suffix_yields_nothing():
    assert nags_from_suffix("~~") == []


def test_suffix_from_nags_ignores_non_suffix_codes():
    assert suffix_from_nags([1, 14]) == "!"


def test_split_suffix_separates_move_from_annotation():
    assert split_suffix("Nf3!?") == ("Nf3", [5])
    assert split_suffix("Qxh7#") == ("Qxh7#", [])
    assert split_suffix("e4") == ("e4", [])


def test_split_suffix_keeps_check_marks_on_the_move():
    assert split_suffix("Qh5+!") == ("Qh5+", [1])


# --------------------------------------------------------------------------
# Notation languages
# --------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("language", "expected"),
    [
        ("en", "Nf3"),
        ("pt", "Cf3"),
        ("es", "Cf3"),
        ("de", "Sf3"),
        ("fr", "Cf3"),
        ("nl", "Pf3"),
        ("pl", "Sf3"),
        ("hu", "Hf3"),
    ],
)
def test_knight_move_across_languages(language, expected):
    assert translate_san("Nf3", source="en", target=language) == expected


@pytest.mark.parametrize(
    ("language", "expected"),
    [("en", "Bb5"), ("pt", "Bb5"), ("es", "Ab5"), ("de", "Lb5"), ("fr", "Fb5")],
)
def test_bishop_move_across_languages(language, expected):
    assert translate_san("Bb5", source="en", target=language) == expected


def test_portuguese_full_set():
    moves = ["Ke2", "Qd1", "Ra1", "Bc4", "Nf3"]
    expected = ["Re2", "Dd1", "Ta1", "Bc4", "Cf3"]
    assert [translate_san(m, source="en", target="pt") for m in moves] == expected


def test_german_import_to_english():
    assert to_english("Sf3", source="de") == "Nf3"
    assert to_english("Lb5", source="de") == "Bb5"
    assert to_english("Dd1", source="de") == "Qd1"
    assert to_english("Tf8", source="de") == "Rf8"


def test_round_trip_through_every_language():
    for language in PIECE_LETTERS:
        localized = translate_san("Nf3", source="en", target=language)
        assert to_english(localized, source=language) == "Nf3"


def test_russian_two_letter_king_is_not_read_as_a_knight():
    # Кр is king, К alone is knight; the longer token must win.
    assert to_english("Кре2", source="ru") == "Ke2"
    assert to_english("Кf3", source="ru") == "Nf3"


def test_pawn_moves_are_language_independent():
    for language in PIECE_LETTERS:
        assert translate_san("exd5", source="en", target=language) == "exd5"
        assert translate_san("e4", source="en", target=language) == "e4"


def test_captures_and_disambiguation_survive_translation():
    assert translate_san("Nbxd7", source="en", target="pt") == "Cbxd7"
    assert translate_san("R1a3", source="en", target="de") == "T1a3"
    assert translate_san("Qxf7+", source="en", target="pt") == "Dxf7+"
    assert translate_san("Qxf7#", source="en", target="es") == "Dxf7#"


def test_promotion_survives_translation():
    assert translate_san("e8=Q+", source="en", target="pt") == "e8=D+"
    assert to_english("e8=D+", source="pt") == "e8=Q+"


@pytest.mark.parametrize("written", ["e8=Q", "e8/Q", "e8Q"])
def test_promotion_spellings_all_normalize_to_the_pgn_form(written):
    assert translate_san(written, source="en", target="en") == "e8=Q"


def test_promotion_with_capture_and_check():
    assert translate_san("dxe8=N+", source="en", target="pt") == "dxe8=C+"


def test_promotion_to_figurine():
    assert to_figurine("e8=Q+") == "e8=♕+"


def test_promotion_is_flagged_on_the_token():
    token = parse_san("e8=Q+")
    assert token.is_promotion
    assert token.promotion == "Q"


def test_disambiguation_is_not_mistaken_for_a_promotion():
    token = parse_san("Nbd7")
    assert not token.is_promotion
    assert token.body == "bd7"
    assert translate_san("Nbd7", source="en", target="de") == "Sbd7"


def test_cyrillic_lookalike_files_are_normalized_to_latin():
    # Cyrillic е (U+0435) and а (U+0430) in place of Latin e and a.
    assert to_english("Кре2", source="ru") == "Ke2"
    assert to_english("Фхd5", source="ru") == "Qxd5"


def test_latin_russian_notation_still_works():
    assert to_english("Крe2", source="ru") == "Ke2"


def test_castling_is_untouched_by_language():
    for language in ("en", "pt", "de", "ru"):
        assert translate_san("O-O", source="en", target=language) == "O-O"
        assert translate_san("O-O-O+", source="en", target=language) == "O-O-O+"


def test_castling_house_style_with_zeros():
    assert translate_san("O-O", castling="0-0") == "0-0"
    assert translate_san("0-0-0", castling="0-0") == "0-0-0"


def test_zero_castling_is_normalized_on_input():
    assert translate_san("0-0", source="en", target="en") == "O-O"


def test_null_moves_pass_through():
    assert translate_san("--", source="en", target="pt") == "--"
    assert parse_san("--").is_null


# --------------------------------------------------------------------------
# Figurine
# --------------------------------------------------------------------------


def test_figurine_conversion():
    assert to_figurine("Nf3") == "♘f3"
    assert to_figurine("Bb5") == "♗b5"
    assert to_figurine("Qxf7+") == "♕xf7+"
    assert to_figurine("Kd2") == "♔d2"
    assert to_figurine("Rae1") == "♖ae1"


def test_figurine_from_a_localized_source():
    assert to_figurine("Cf3", source="pt") == "♘f3"


def test_figurine_leaves_pawn_moves_alone():
    assert to_figurine("exd5") == "exd5"
    assert to_figurine("O-O") == "O-O"


def test_figurine_input_is_understood():
    assert to_english("♘f3", source="en") == "Nf3"


def test_figurine_uses_outline_glyphs():
    assert FIGURINES["N"] == "♘"
    assert FIGURINES["K"] == "♔"


def test_parse_san_exposes_the_english_piece_key():
    token = parse_san("Cf3", language="pt")
    assert token.piece == "N"
    assert token.body == "f3"
    assert token.check == ""


def test_parse_san_separates_check_and_annotation():
    token = parse_san("Dxf7+!!", language="pt")
    assert token.piece == "Q"
    assert token.body == "xf7"
    assert token.check == "+"
    assert token.nags == [3]


# --------------------------------------------------------------------------
# Language detection
# --------------------------------------------------------------------------


def test_detect_english():
    assert detect_language(["e4", "e5", "Nf3", "Nc6", "Bb5"]) == "en"


def test_detect_german():
    assert detect_language(["e4", "e5", "Sf3", "Sc6", "Lb5", "Sf6"]) == "de"


def test_detect_falls_back_to_english_without_piece_moves():
    assert detect_language(["e4", "e5", "d4", "exd4"]) == "en"
    assert detect_language([]) == "en"


def test_detect_ignores_castling_and_null_moves():
    assert detect_language(["O-O", "--", "0-0-0"]) == "en"


def test_language_names_are_available_for_the_ui():
    names = language_names()
    assert names["pt"] == "Português"
    assert set(names) == set(PIECE_LETTERS)
