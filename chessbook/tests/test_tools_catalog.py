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
    assert "CBH2_" in source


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


ANALYSED = (
    '[Event "Study"]\n[White "Alice"]\n[Black "Bob"]\n[Result "*"]\n\n'
    '1. e4 e5 (1... c5 2. Nc3 $6 a6 (2... d6 3. f4 $2)) 2. Nf3 $2 *\n'
)


def _positions(tsv):
    return {line.split("\t")[1]: line.split("\t")[0].split(" ")[0] for line in tsv.splitlines()}


def test_a_card_shows_the_position_of_its_own_line():
    expected = {
        "Nf3": "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR",
        "Nc3": "rnbqkbnr/pp1ppppp/8/2p5/4P3/8/PPPP1PPP/RNBQKBNR",
        "f4": "rnbqkbnr/pp2pppp/3p4/2p5/4P3/2N5/PPPP1PPP/R1BQKBNR",
    }
    assert _positions(run_tool("export-anki", {"text": ANALYSED})["tsv"]) == expected
    exercises = run_tool("generate-exercises", {"text": ANALYSED})["exercises"]
    assert {e["move"]: e["fen_before"].split(" ")[0] for e in exercises} == expected
    assert {e["move"]: e["kind"] for e in exercises} == {
        "Nf3": "blunder", "Nc3": "mistake", "f4": "blunder",
    }


def test_an_unfinished_game_is_nobodys_loss():
    text = ANALYSED + "\n" + ANALYSED.replace('"*"', '"1-0"').replace(" *\n", " 1-0\n")
    players = run_tool("player-report", {"text": text})["players"]
    assert players["Alice"] == {"games": 2, "wins": 1, "draws": 0, "losses": 0}
    assert players["Bob"] == {"games": 2, "wins": 0, "draws": 0, "losses": 1}


def test_latex_special_characters_are_escaped_once():
    text = PGN.replace('"A"', '"A_B {50% $5} #1 & ~C ^D"')
    latex = run_tool("export-latex", {"text": text})["latex"]
    assert (
        r"A\_B \{50\% \$5\} \#1 \& \textasciitilde{}C \textasciicircum{}D" in latex
    )


def test_the_repertoire_can_be_limited_to_one_player():
    assert len(run_tool("repertoire-report", {"text": ANALYSED, "player": "alice"})["repertoire"]) == 1
    assert run_tool("repertoire-report", {"text": ANALYSED, "player": "carol"})["repertoire"] == []


def test_every_listed_tool_can_be_run():
    identifiers = [entry["id"] for entry in tool_catalog()]
    assert len(identifiers) == len(set(identifiers)) == 25
    for name in identifiers:
        # With nothing to work on, a tool may refuse, but it is a known one.
        try:
            assert isinstance(run_tool(name, {}), dict)
        except ValueError as error:
            assert "unknown tool" not in str(error)


def _game(white, black, result, moves, extra=""):
    return f'[White "{white}"]\n[Black "{black}"]\n[Result "{result}"]\n{extra}\n{moves} {result}\n\n'


def test_unknown_players_are_not_counted_as_people():
    text = _game("?", "Ana", "1-0", "1. e4") + _game("-", "Ana", "0-1", "1. d4")
    assert run_tool("book-statistics", {"text": text})["statistics"]["players"] == {"Ana": 2}
    assert run_tool("player-report", {"text": text})["players"] == {
        "Ana": {"games": 2, "wins": 1, "draws": 0, "losses": 1}
    }


def test_reports_number_games_from_one():
    first = _game("A", "B", "*", "1. e4 {[%theme pin]} e5 $4")
    text = first + _game("A", "B", "*", "1. d4 $6 d5") + first
    exercises = run_tool("generate-exercises", {"text": text})["exercises"]
    assert [(e["game"], e["kind"]) for e in exercises] == [
        (1, "blunder"), (2, "mistake"), (3, "blunder"),
    ]
    assert [row["game"] for row in run_tool("theme-report", {"text": text})["themes"]] == [1, 2, 3]
    assert run_tool("duplicate-games", {"text": text})["duplicates"] == [{"game": 3, "same_as": 1}]
    latex = run_tool("export-latex", {"text": text})["latex"]
    assert latex.index("Game 1}") < latex.index("Game 2}") < latex.index("Game 3}")
    assert "Game 0}" not in latex


def test_an_exercise_from_a_set_up_position_starts_there():
    fen = "8/8/4k3/8/8/8/4P3/4K3 w - - 0 1"
    text = _game("A", "B", "*", "1. e4 $2", f'[SetUp "1"]\n[FEN "{fen}"]\n')
    assert run_tool("generate-exercises", {"text": text})["exercises"][0]["fen_before"] == fen
