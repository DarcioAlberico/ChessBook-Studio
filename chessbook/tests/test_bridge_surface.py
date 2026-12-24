"""Contract tests for the less frequently used JSON bridge endpoints."""

from __future__ import annotations

import json
from pathlib import Path

import chess
import pytest
from PIL import Image

from sigil_chess import bridge
from sigil_chess.core.pgn import read_pgn_file

CORPUS = Path(__file__).parent / "corpus" / "pgn"
START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"


def call(function, payload=None):
    raw = "{}" if payload is None else json.dumps(payload)
    return json.loads(function(raw))


def game_payload() -> dict:
    game = read_pgn_file(str(CORPUS / "01_simple.pgn")).games[0]
    return game.to_dict()


def test_caret_and_piece_set_are_json_contracts():
    caret = call(bridge.caret_position_json, {"text": "1. e4 e5", "offset": 5})
    assert caret["ok"] is True

    pieces = call(bridge.piece_set_json, {"light": "#fff", "dark": "#111"})
    assert pieces["square_size"] > 0
    assert {"K", "k", "P", "p"} <= set(pieces["pieces"])
    assert pieces["pieces"]["K"].startswith("<svg")
    assert bridge._square_name(0) == "a1"


def test_position_reports_pieces_moves_and_invalid_fen():
    default_position = call(bridge.position_json, {})
    assert default_position["pieces"]["e1"] == "K"

    position = call(bridge.position_json, {"fen": START, "legal_moves": False})
    assert position["pieces"]["e1"] == "K"
    assert position["turn"] == "w"
    assert "legal_moves" not in position

    with_moves = call(bridge.position_json, {"fen": START})
    assert "e2e4" in with_moves["legal_moves"]

    invalid = call(bridge.position_json, {"fen": "not a position"})
    assert invalid["ok"] is False
    assert "unusable FEN" in invalid["error"]

    en_passant = call(
        bridge.position_json,
        {"fen": "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1"},
    )
    assert en_passant["en_passant"] == "d6"


def test_destinations_handles_normal_and_invalid_origins():
    result = call(bridge.destinations_json, {"fen": START, "from": "e2"})
    assert result["destinations"] == ["e3", "e4"]
    assert result["promotions"] == []

    invalid = call(bridge.destinations_json, {"fen": START, "from": "x9"})
    assert invalid["ok"] is False
    assert "not a square" in invalid["error"]

    promotion = call(
        bridge.destinations_json,
        {"fen": "4k3/P7/8/8/8/8/8/4K3 w - - 0 1", "from": "a7"},
    )
    assert promotion["promotions"] == ["a8"]

    bad_position = call(bridge.destinations_json, {"fen": "bad", "from": "a1"})
    assert bad_position["ok"] is False


def test_apply_move_covers_legal_illegal_and_promotion_paths():
    legal = call(bridge.apply_move_json, {"fen": START, "uci": "e2e4"})
    assert legal["legal"] is True
    assert legal["san"] == "e4"

    illegal = call(bridge.apply_move_json, {"fen": START, "uci": "e2e5"})
    assert illegal["legal"] is False
    assert "not a legal move" in illegal["reason"]

    promotion_fen = "4k3/P7/8/8/8/8/8/4K3 w - - 0 1"
    pending = call(bridge.apply_move_json, {"fen": promotion_fen, "from": "a7", "to": "a8"})
    assert pending["needs_promotion"] is True
    assert pending["choices"] == ["q", "r", "b", "n"]

    promoted = call(
        bridge.apply_move_json,
        {"fen": promotion_fen, "from": "a7", "to": "a8", "promotion": "q"},
    )
    assert promoted["legal"] is True
    assert promoted["uci"] == "a7a8q"

    malformed = call(bridge.apply_move_json, {"fen": START, "uci": "nope"})
    assert malformed["legal"] is False
    assert "not a move" in malformed["reason"]

    bad_position = call(bridge.apply_move_json, {"fen": "bad", "uci": "e2e4"})
    assert bad_position["ok"] is False


def test_setup_position_normalises_invalid_setup_values():
    result = call(
        bridge.setup_position_json,
        {"pieces": {"e1": "K", "e8": "k"}, "turn": "x", "halfmove": -2, "fullmove": 0},
    )
    assert result["fen"] == "4k3/8/8/8/8/8/8/4K3 w - - 0 1"
    assert result["report"]["ok"] is True


def test_edit_game_reports_unknown_operation_and_supports_comments():
    game = game_payload()
    unknown = call(bridge.edit_game_json, {"game": game, "operation": "missing", "path": []})
    assert unknown["ok"] is False

    edited = call(
        bridge.edit_game_json,
        {"game": game, "operation": "comment", "path": [0], "text": "important"},
    )
    assert edited["ok"] is True
    assert edited["result"]["game"]["moves"][0]["comment_after"] == "important"

    nags = call(
        bridge.edit_game_json,
        {"game": game, "operation": "nags", "path": [0], "nags": [1, 2]},
    )
    assert nags["ok"] is True

    for operation in ("promote", "demote", "delete_variation", "delete_from"):
        result = call(bridge.edit_game_json, {"game": game, "operation": operation, "path": [999]})
        assert result["ok"] is True


def test_classification_and_book_options_return_complete_surfaces():
    classified = call(bridge.classify_game_json, {"game": game_payload(), "derive_themes": False})
    assert classified["ok"] is True
    assert "eco" in classified and "endgame" in classified and "themes" in classified

    options = call(bridge.book_options_json)
    assert options["templates"]
    assert "svg" in options["diagram_modes"]
    assert options["defaults"]


def test_bridge_tolerates_missing_font_profiles(monkeypatch):
    import sigil_chess.render.fontprofile as fontprofile

    def fail_profiles():
        raise OSError("profile directory unavailable")

    monkeypatch.setattr(fontprofile, "available_profiles", fail_profiles)
    options = call(bridge.book_options_json)
    assert options["ok"] is True
    assert options["font_profiles"] == []

    monkeypatch.setattr(fontprofile, "available_profiles", lambda: {"broken": Path("x")})
    monkeypatch.setattr(fontprofile, "load_profile", lambda _: (_ for _ in ()).throw(ValueError("broken")))
    profiles = call(bridge.font_profiles_json)
    assert profiles["ok"] is True
    assert profiles["profiles"][0]["error"] == "ValueError: broken"


def test_bridge_lists_shared_user_tools():
    tools = call(bridge.tools_json)["tools"]
    ids = {entry["id"] for entry in tools}
    assert "render-diagram" in ids
    assert "prepare-translation" in ids


def test_build_book_returns_text_and_binary_files(tmp_path):
    cache = tmp_path / "book-cache.json"
    result = call(
        bridge.build_book_json,
        {"games": [game_payload()], "spec": {}, "cache_path": str(cache)},
    )
    assert result["ok"] is True
    assert result["game_count"] == 1
    assert result["files"]
    assert result["cache_stats"]
    assert cache.exists()


def test_export_book_supports_single_folder_and_printable_modes():
    files = {
        "OEBPS/Text/chapter.xhtml": {
            "text": '<html><body><section><h1>Game</h1></section></body></html>'
        },
        "OEBPS/Images/empty.svg": {"text": "<svg xmlns=\"http://www.w3.org/2000/svg\"/>"},
        "OEBPS/Images/raw.bin": {"base64": "AA=="},
    }
    for mode in ("single", "folder", "printable"):
        result = call(bridge.export_book_json, {"files": files, "title": "Test", "mode": mode})
        assert result["ok"] is True
        assert result["sections"] >= 0
        assert result["mode"] == mode


def test_reports_and_validation_accept_empty_books():
    report = call(bridge.book_report_json, {"documents": [], "stylesheets": [], "files": []})
    assert report["ok"] is True
    assert report["games"] == []
    assert report["diagrams"] == []

    validation = call(bridge.validate_book_json, {"documents": [], "stylesheets": [], "files": []})
    assert validation["ok"] is True
    assert "issues" in validation


def test_font_endpoints_and_vision_errors_are_structured(tmp_path):
    profiles = call(bridge.font_profiles_json)
    assert profiles["ok"] is True
    assert profiles["profiles"]

    sample = call(bridge.font_sample_json, {"fen": START, "profile": "chessmerida"})
    assert sample["ok"] is True
    assert "cb-font-board" in sample["xhtml"]
    assert sample["css"]

    missing = call(bridge.read_diagram_json, {})
    assert missing["ok"] is False
    assert "no image" in missing["error"]

    unreadable = call(bridge.read_diagram_json, {"path": "does-not-exist.png"})
    assert unreadable["ok"] is True
    assert unreadable["detection"]["ok"] is False

    # Exercise the user-selected crop path even though this deliberately blank
    # image cannot produce a board detection.
    image_path = tmp_path / "bridge-blank.png"
    Image.new("L", (80, 80), 255).save(image_path)
    cropped = call(
        bridge.read_diagram_json,
        {"path": str(image_path), "region": {"left": 2, "top": 2, "width": 20, "height": 20}},
    )
    assert cropped["ok"] is True
    assert cropped["detection"]["ok"] is False

    scan = call(bridge.scan_diagrams_json, {"images": []})
    assert scan["ok"] is True


def test_engine_status_rescan_is_safe_without_an_engine():
    result = call(bridge.engine_status_json, {"rescan": True, "probe_all": False})
    assert result["ok"] is True
    assert isinstance(result["available"], bool)


def test_promotion_helper_rejects_non_promotion_moves():
    board = chess.Board()
    assert not bridge._needs_promotion(board, chess.Move.from_uci("e2e4"))
    assert not bridge._needs_promotion(board, chess.Move.from_uci("e2e4q"))
    assert not bridge._needs_promotion(board, chess.Move.from_uci("a1a2"))
    assert not bridge._needs_promotion(board, chess.Move.from_uci("a3a4"))


def test_font_inventory_ignores_a_corrupt_font(monkeypatch):
    import fontTools.ttLib

    def broken_font(*args, **kwargs):
        raise ValueError("bad font")

    monkeypatch.setattr(fontTools.ttLib, "TTFont", broken_font)
    assert isinstance(bridge._installed_font_families(), set)


@pytest.mark.parametrize(
    ("fen", "castling"),
    [
        ("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", "KQkq"),
        ("r3k2r/8/8/8/8/8/8/R3K2R w Kq - 0 1", "Kq"),
        ("4k3/8/8/8/8/8/8/4K3 w - - 0 1", "-"),
    ],
)
def test_position_reports_the_castling_rights(fen, castling):
    assert call(bridge.position_json, {"fen": fen})["castling"] == castling
