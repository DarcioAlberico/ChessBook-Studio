"""Tests for the online-translation preparation flow."""

import base64

import pytest

from sigil_chess.core.game import Game
from sigil_chess.core.translation import (
    decode_header,
    decode_snapshot,
    encode_header,
    encode_snapshot,
    extract_snapshots,
    protect_game,
    restore_game,
    snapshot_svg,
)
from sigil_chess.layout.book import BookSpec, build


def test_headers_round_trip_without_translator_friendly_text():
    value = "Yusupov — Português / ção"
    encoded = encode_header(value)
    assert encoded.startswith("CBH2_")
    assert value not in encoded
    assert decode_header(encoded) == value


def test_decode_header_rejects_partial_or_concatenated_tokens():
    assert decode_header("CBH1_Finais") == "CBH1_Finais"
    assert decode_header("CBH1_SXNjaGlhIChCBH1_Pw") == "CBH1_SXNjaGlhIChCBH1_Pw"


def test_numeric_snapshot_round_trips_and_validates():
    game = Game(
        headers={"White": "A & B", "Event": "Lição"},
        start_fen="8/8/8/8/8/7p/3N1K2/7k w - - 0 1",
    )
    token = encode_snapshot(game)
    decoded = decode_snapshot(token)
    assert decoded["headers"] == game.headers
    assert decoded["start_fen"] == game.start_fen
    assert decode_snapshot(token[:-1] + ("0" if token[-1] != "0" else "1")) is None
    assert extract_snapshots(snapshot_svg(game))[0] == decoded


def test_protected_game_round_trips_headers():
    game = Game(headers={"White": "Kasparov", "Event": "Partida"})
    protected = protect_game(game)
    assert protected.headers["White"].startswith("CBH2_")
    assert restore_game(protected).headers == game.headers


def test_translation_mode_has_no_diagrams_and_keeps_protected_pgn():
    game = Game(
        headers={"Event": "Study", "White": "Author"},
        start_fen="8/8/4k3/8/8/8/4P3/4K3 w - - 0 1",
        start_diagram=True,
    )
    result = build([game], BookSpec(translation_mode=True, indexes=[]))
    chapter = result.files["OEBPS/Text/chapter_001.xhtml"].decode("utf-8")
    source = result.files["OEBPS/chess/games/game_0001.pgn"].decode("utf-8")

    assert result.diagram_count == 0
    assert "cb-diagram" not in chapter
    assert "CBH2_" in chapter
    assert "CBH2_" in source
    assert '"translation_mode": true' in result.files["OEBPS/chess/project.json"].decode()


def test_an_empty_header_is_restored_empty():
    game = Game(headers={"White": "A", "Round": ""})
    assert restore_game(protect_game(game)).headers == game.headers


@pytest.mark.parametrize("damaged", [
    "CBH2_",
    "CBH2_x_1_65",
    "CBH2_1_1",
    "CBH2_1_1_65",
    "CBH2_1_1_99999999999",
    "CBH2_1_1_A",
    "CBH1_\u00e9",
    "CBH1_AQ",  # decodes to a control character
])
def test_a_damaged_token_is_left_as_it_is(damaged):
    assert decode_header(damaged) == damaged
    assert decode_snapshot(damaged.replace("CBH2_", "CBS2_")) is None


def test_a_snapshot_must_hold_headers():
    for payload in ("[]", "{}", "not json"):
        token = "CBS2_" + encode_header(payload).removeprefix("CBH2_")
        assert decode_snapshot(token) is None


@pytest.mark.parametrize("value", ["Lição 1", "Ivanov", "A B"])
def test_books_protected_by_an_older_version_are_still_restored(value):
    token = "CBH1_" + base64.urlsafe_b64encode(value.encode("utf-8")).decode("ascii").rstrip("=")
    assert decode_header(token) == value
