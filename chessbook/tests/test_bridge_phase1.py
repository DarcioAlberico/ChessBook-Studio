"""Tests for the Phase 1 additions to the C++ bridge."""

from __future__ import annotations

import json
import xml.etree.ElementTree as ET
from pathlib import Path

from sigil_chess import BRIDGE_SCHEMA
from sigil_chess.bridge import parse_pgn_json, render_diagram_json

CORPUS = Path(__file__).parent / "corpus" / "pgn"


def load(raw: str) -> dict:
    return json.loads(raw)


def call_parse(**request) -> dict:
    return load(parse_pgn_json(json.dumps(request)))


def call_render(**request) -> dict:
    return load(render_diagram_json(json.dumps(request)))


# --------------------------------------------------------------------------
# PGN
# --------------------------------------------------------------------------


def test_parse_pgn_returns_games():
    text = (CORPUS / "01_simple.pgn").read_text(encoding="utf-8")
    payload = call_parse(text=text, path="01_simple.pgn")
    assert payload["ok"] is True
    assert payload["schema"] == BRIDGE_SCHEMA
    report = payload["report"]
    assert report["game_count"] == 1
    assert report["games"][0]["headers"]["White"] == "Carlsen, Magnus"
    assert len(report["games"][0]["moves"]) == 16


def test_parse_pgn_reports_problems_as_data():
    payload = call_parse(text='[Result "*"]\n\n1. e4 e5 2. Qz9 Bc5 *')
    assert payload["ok"] is True
    codes = {i["code"] for i in payload["report"]["issues"]}
    assert codes & {"pgn.illegal_move", "pgn.unparsed_token"}


def test_headers_only_drops_the_move_lists():
    text = (CORPUS / "14_many_games.pgn").read_text(encoding="utf-8")
    full = call_parse(text=text)["report"]
    light = call_parse(text=text, headers_only=True)["report"]

    assert light["game_count"] == full["game_count"] == 500
    assert "moves" not in light["games"][0]
    assert light["games"][0]["ply_count"] == 5
    # The point of the mode is payload size. The saving here is modest only
    # because the corpus games are five plies long and headers dominate; a real
    # book's forty-move games shrink far more.
    assert len(json.dumps(light)) < len(json.dumps(full)) / 3


def test_parse_pgn_on_empty_input():
    payload = call_parse(text="")
    assert payload["ok"] is True
    assert payload["report"]["game_count"] == 0


def test_parse_pgn_with_a_malformed_request():
    payload = load(parse_pgn_json("{not json"))
    assert payload["ok"] is False
    assert payload["schema"] == BRIDGE_SCHEMA


# --------------------------------------------------------------------------
# Rendering
# --------------------------------------------------------------------------


def test_render_diagram_returns_svg_and_metadata():
    payload = call_render(fen="8/8/8/4k3/8/8/4P3/4K3 w - - 0 1")
    assert payload["ok"] is True
    ET.fromstring(payload["svg"])
    assert payload["byte_size"] == len(payload["svg"].encode("utf-8"))
    assert payload["cache_key"]
    assert payload["alt_text"].startswith("Chess diagram")


def test_render_diagram_honours_options():
    payload = call_render(
        fen="8/8/8/4k3/8/8/4P3/4K3 w - - 0 1",
        options={"size_mm": 70, "coordinates": True, "orientation": "black"},
    )
    assert 'width="70mm"' in payload["svg"]
    assert "<text" in payload["svg"]
    assert payload["width_mm"] == 70


def test_unknown_options_are_ignored_not_refused():
    # A newer interface talking to an older core must degrade, not fail.
    payload = call_render(
        fen="8/8/8/4k3/8/8/4P3/4K3 w - - 0 1",
        options={"size_mm": 50, "sparkles": True, "future_thing": 3},
    )
    assert payload["ok"] is True
    assert payload["ignored_options"] == ["future_thing", "sparkles"]
    assert 'width="50mm"' in payload["svg"]


def test_render_diagram_rejects_an_unreadable_fen_as_data():
    payload = call_render(fen="garbage")
    assert payload["ok"] is False
    assert "ValueError" in payload["error"]
    assert payload["schema"] == BRIDGE_SCHEMA


def test_render_diagram_accepts_a_placement_only_fen():
    payload = call_render(fen="4k3/8/8/8/8/8/8/4K3")
    assert payload["ok"] is True
    assert payload["fen"] == "4k3/8/8/8/8/8/8/4K3 w - - 0 1"
