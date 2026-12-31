"""Tests for the boundary in sigil_chess.bridge.

The contract these lock down: JSON in, JSON out, never an exception, always a
schema field. A caller that only knows JSON has no way to recover from a thrown error, so
the boundary must turn every failure into data.
"""

from __future__ import annotations

import json

from sigil_chess import BRIDGE_SCHEMA
from sigil_chess.bridge import (
    diagnostics,
    game_to_pgn_json,
    parse_epd_json,
    parse_pgn_json,
    translate_notation_json,
    validate_fen_json,
)


def load(raw: str) -> dict:
    return json.loads(raw)


def test_every_reply_carries_the_schema_version():
    for raw in (
        diagnostics(),
        validate_fen_json("4k3/8/8/8/8/8/8/4K3 w - - 0 1"),
        parse_epd_json("4k3/8/8/8/8/8/8/4K3 w - -"),
        translate_notation_json('{"tokens": ["Nf3"], "target": "pt"}'),
    ):
        assert load(raw)["schema"] == BRIDGE_SCHEMA


def test_diagnostics_reports_the_required_dependency():
    payload = load(diagnostics())
    assert payload["ok"] is True
    assert payload["python"].startswith("3.")
    by_module = {d["module"]: d for d in payload["dependencies"]}
    assert by_module["chess"]["required"] is True
    assert by_module["chess"]["present"] is True
    assert by_module["chess"]["version"]


def test_diagnostics_lists_the_optional_dependencies():
    payload = load(diagnostics())
    modules = {d["module"] for d in payload["dependencies"]}
    assert {"chess", "numpy", "PIL", "fontTools"} <= modules


def test_validate_fen_round_trip():
    payload = load(validate_fen_json("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"))
    assert payload["ok"] is True
    assert payload["report"]["ok"] is True
    assert payload["report"]["issues"] == []


def test_validate_fen_reports_issues_as_data():
    payload = load(validate_fen_json("4k3/8/8/8/8/8/8/4K3 w K - 0 1"))
    assert payload["ok"] is True  # the call succeeded
    assert payload["report"]["ok"] is False  # the position did not
    codes = {i["code"] for i in payload["report"]["issues"]}
    assert "castling.no_rook" in codes


def test_validate_fen_never_raises_on_garbage():
    payload = load(validate_fen_json("!!! not a fen !!!"))
    assert payload["ok"] is True
    assert payload["report"]["ok"] is False
    assert payload["report"]["normalized"] is None


def test_parse_epd_returns_operations():
    payload = load(parse_epd_json('4k3/8/8/8/8/8/8/4K3 w - - bm Kd2; id "t";'))
    assert payload["record"]["id"] == "t"
    assert payload["record"]["best_moves"] == ["Kd2"]


def test_translate_notation_to_portuguese():
    payload = load(
        translate_notation_json(
            json.dumps({"tokens": ["Nf3", "Bb5", "Qd1", "O-O"], "target": "pt"})
        )
    )
    assert payload["tokens"] == ["Cf3", "Bb5", "Dd1", "O-O"]


def test_translate_notation_detects_the_source_when_omitted():
    payload = load(
        translate_notation_json(json.dumps({"tokens": ["Sf3", "Lb5"], "target": "en"}))
    )
    assert payload["source"] == "de"
    assert payload["tokens"] == ["Nf3", "Bb5"]


def test_translate_notation_figurine():
    payload = load(
        translate_notation_json(json.dumps({"tokens": ["Nf3"], "figurine": True}))
    )
    assert payload["tokens"] == ["♘f3"]


def test_malformed_request_comes_back_as_an_error_not_an_exception():
    payload = load(translate_notation_json("{not json"))
    assert payload["ok"] is False
    assert "JSONDecodeError" in payload["error"]
    assert payload["detail"]


def test_error_replies_still_carry_the_schema():
    assert load(translate_notation_json("{not json"))["schema"] == BRIDGE_SCHEMA


PGN_SAMPLE = """[Event "Test"]
[Site "?"]
[Date "2026.08.04"]
[Round "?"]
[White "Kasparov, Garry"]
[Black "Topalov, Veselin"]
[Result "1-0"]

1. e4 d6 {a quiet start} 2. d4 Nf6 (2... g6 3. Nc3) 3. Nc3 g6 1-0
"""


def test_a_game_makes_the_round_trip_back_to_pgn():
    """Parse, write, parse again: the second reading must match the first.

    This is what makes an accepted annotation reach the author's file rather
    than living in a panel. A round trip that silently dropped a variation
    would turn "apply" into "delete the analysis".
    """
    first = load(parse_pgn_json(json.dumps({"text": PGN_SAMPLE})))["report"]["games"][0]
    written = load(game_to_pgn_json(json.dumps({"game": first})))
    assert written["ok"] is True

    second = load(parse_pgn_json(json.dumps({"text": written["pgn"]})))["report"]["games"][0]
    assert [m["san"] for m in second["moves"]] == [m["san"] for m in first["moves"]]
    assert second["headers"]["White"] == "Kasparov, Garry"
    assert second["result"] == "1-0"
    # The comment and the variation, which are the parts a careless writer loses.
    assert second["moves"][1]["comment_after"] == "a quiet start"
    assert second["moves"][3]["variations"][0][0]["san"] == "g6"


def test_annotations_added_to_a_game_survive_the_write():
    game = load(parse_pgn_json(json.dumps({"text": PGN_SAMPLE})))["report"]["games"][0]
    game["moves"][3]["nags"] = [2, 16]        # ? and ±, as the engine would offer
    written = load(game_to_pgn_json(json.dumps({"game": game})))
    reread = load(parse_pgn_json(json.dumps({"text": written["pgn"]})))["report"]["games"][0]
    assert sorted(reread["moves"][3]["nags"]) == [2, 16]


def test_raw_bytes_go_through_encoding_detection():
    """A Russian PGN in Windows-1251 keeps its Cyrillic comments.

    An importer sends the file as ``bytes_base64`` precisely so that the
    core, not the caller, decides the encoding. Decoding CP1251 as UTF-8 first would
    hand over a string full of U+FFFD, and that is what the reader used to see
    in every comment of a Chess Assistant export.
    """
    import base64

    pgn = (
        '[Event "Чемпионат"]\n[White "Юсупов, Артур"]\n[Black "Дворецкий, Марк"]\n'
        '[Result "1-0"]\n\n1. e4 {Обучение шахматам} e5 1-0\n'
    )
    request = {"bytes_base64": base64.b64encode(pgn.encode("cp1251")).decode("ascii")}
    report = load(parse_pgn_json(json.dumps(request)))["report"]
    assert report["encoding"] == "cp1251"
    game = report["games"][0]
    assert game["headers"]["White"] == "Юсупов, Артур"
    assert game["moves"][0]["comment_after"] == "Обучение шахматам"
    assert "�" not in json.dumps(game, ensure_ascii=False)
