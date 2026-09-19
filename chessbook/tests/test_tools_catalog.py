from sigil_chess.tools import run_tool, tool_catalog


PGN = '[Event "Test"]\n[White "A"]\n[Black "B"]\n[Result "1-0"]\n\n1. e4 e5 1-0\n'


def test_catalog_exposes_core_user_tools():
    ids = {entry["id"] for entry in tool_catalog()}
    assert {"validate-fen", "render-diagram", "prepare-translation", "build-book"} <= ids
    assert {"analyze-position", "recognize-diagram", "export-book"} <= ids


def test_book_statistics_tool_is_json_serializable():
    result = run_tool("book-statistics", {"text": PGN})
    assert result["statistics"]["games"] == 1
    assert result["statistics"]["plies"] == 2


def test_translation_tool_omits_diagrams():
    result = run_tool("prepare-translation", {"text": PGN})
    assert result["diagram_count"] == 0
    source = result["files"]["OEBPS/chess/games/game_0001.pgn"]
    if isinstance(source, bytes):
        source = source.decode("utf-8")
    assert "CBH1_" in source


def test_position_tools_support_validation_and_both_renderers():
    fen = "8/8/4k3/8/8/8/4P3/4K3 w - - 0 1"
    assert run_tool("validate-fen", {"fen": fen})["report"]["normalized"]
    assert run_tool("render-diagram", {"fen": fen, "mode": "svg"})["svg"]
    font = run_tool("render-diagram", {"fen": fen, "mode": "font"})
    assert font["profile"] == "chessmerida"


def test_parse_exercises_finalize_and_build_tools():
    marked = (
        '[Event "Study"]\n[White "A"]\n[Black "B"]\n[Result "*"]\n'
        '[FEN "8/8/4k3/8/8/8/4P3/4K3 w - - 0 1"]\n[SetUp "1"]\n\n'
        '1. e4 $2 Kd6 *\n'
    )
    parsed = run_tool("parse-pgn", {"text": marked})
    assert parsed["games"]
    exercises = run_tool("generate-exercises", {"text": marked})["exercises"]
    assert exercises[0]["move"] == "e4"
    assert run_tool("finalize-translation", {"text": marked})["diagram_count"] == 1
    assert run_tool("build-book", {"text": PGN, "spec": {}})["files"]


def test_unknown_tool_is_rejected():
    try:
        run_tool("not-a-tool", {})
    except ValueError as error:
        assert "unknown tool" in str(error)
    else:
        raise AssertionError("unknown tool was accepted")


def test_bridge_backed_tools_and_external_handoff():
    translated = run_tool(
        "translate-notation",
        {"tokens": ["Nf3"], "source": "en", "target": "pt"},
    )
    assert translated["tokens"]
    classified = run_tool(
        "classify-game",
        {"game": {"headers": {"White": "A", "Black": "B"}, "moves": []}},
    )
    assert "eco" in classified
    assert run_tool("external-ocr-handoff", {})["services"]


def test_reports_and_exports_cover_the_remaining_tool_surface():
    marked = (
        '[Event "Study"]\n[White "Alice"]\n[Black "Bob"]\n[Result "1-0"]\n\n'
        '1. e4 $2 e5 1-0\n'
    )
    assert run_tool("opening-report", {"text": marked})["openings"]
    assert run_tool("theme-report", {"text": marked})["themes"]
    players = run_tool("player-report", {"text": marked})["players"]
    assert players["Alice"]["wins"] == 1
    assert run_tool("duplicate-games", {"text": marked + "\n" + marked})["duplicates"]
    assert "CBH1_" not in run_tool("export-pgn", {"text": marked})["pgn"]
    assert "\\documentclass" in run_tool("export-latex", {"text": marked})["latex"]
    assert "\t" in run_tool("export-anki", {"text": marked})["tsv"]
    assert run_tool("repertoire-report", {"text": marked, "player": "alice"})["repertoire"]
