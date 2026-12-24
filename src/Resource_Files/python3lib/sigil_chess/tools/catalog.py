"""Common registry and implementations for ChessBook tools."""

from __future__ import annotations

import json
from collections import Counter
from collections.abc import Callable, Iterator
from dataclasses import asdict, dataclass
from typing import Any

import chess

from sigil_chess.core.eco import classify_game
from sigil_chess.core.fen import validate_fen
from sigil_chess.core.game import Game, Move
from sigil_chess.core.pgn import game_to_pgn, parse_pgn_text
from sigil_chess.core.themes import collect_themes
from sigil_chess.core.translation import protect_game, restore_game
from sigil_chess.layout.book import BookSpec, build
from sigil_chess.render.fontdiag import FontDiagramOptions, render_font_diagram
from sigil_chess.render.svg import RenderOptions, render_svg


@dataclass(frozen=True)
class Tool:
    id: str
    name: str
    category: str
    description: str

    def to_dict(self) -> dict[str, str]:
        return asdict(self)


TOOL_CATALOG = (
    Tool("validate-fen", "Validate FEN", "positions", "Validate a chess position."),
    Tool("render-diagram", "Render diagram", "positions", "Render SVG or chess-font board."),
    Tool("parse-pgn", "Parse PGN", "games", "Read games and structured issues."),
    Tool("book-statistics", "Book statistics", "games", "Summarize a PGN collection."),
    Tool("generate-exercises", "Generate exercises", "training", "Find annotated candidate positions."),
    Tool("prepare-translation", "Prepare translation", "translation", "Protect headers and omit diagrams."),
    Tool("finalize-translation", "Finalize translation", "translation", "Restore headers and rebuild diagrams."),
    Tool("build-book", "Build book", "publishing", "Build an EPUB book from games."),
    Tool("translate-notation", "Translate notation", "notation", "Translate SAN between languages."),
    Tool("classify-game", "Classify game", "analysis", "Classify opening, endgame and themes."),
    Tool("analyze-position", "Analyze position", "analysis", "Analyze a FEN with a configured engine."),
    Tool("analyze-game", "Analyze game", "analysis", "Review a complete game with an engine."),
    Tool("validate-book", "Validate book", "quality", "Validate XHTML, moves, diagrams and fonts."),
    Tool("recognize-diagram", "Recognize diagram", "ocr", "Read a diagram image into a FEN."),
    Tool("scan-diagrams", "Scan diagrams", "ocr", "Process diagram images in batch."),
    Tool("export-book", "Export book", "publishing", "Export an EPUB book to HTML or printable output."),
    Tool("external-ocr-handoff", "External OCR handoff", "ocr", "List browser handoffs for external OCR services."),
    Tool("opening-report", "Opening report", "openings", "Group games by ECO opening."),
    Tool("theme-report", "Theme report", "training", "Detect tactical and endgame themes."),
    Tool("player-report", "Player report", "statistics", "Summarize results by player."),
    Tool("duplicate-games", "Duplicate games", "quality", "Find duplicate game records."),
    Tool("export-anki", "Export Anki", "training", "Export exercises as Anki TSV."),
    Tool("export-latex", "Export LaTeX", "publishing", "Export a PGN collection as LaTeX."),
    Tool("export-pgn", "Export PGN", "publishing", "Normalize and export PGN text."),
    Tool("repertoire-report", "Repertoire report", "openings", "Build a player opening repertoire."),
)


def tool_catalog() -> list[dict[str, str]]:
    return [tool.to_dict() for tool in TOOL_CATALOG]


def _games(text: str) -> tuple[list[Game], list[dict[str, Any]]]:
    report = parse_pgn_text(text)
    return report.games, [issue.to_dict() for issue in report.issues]


def _statistics(games: list[Game]) -> dict[str, Any]:
    results = Counter(game.result for game in games)
    players = Counter(
        name
        for game in games
        for name in (game.white, game.black)
        if name and name not in ("?", "-")
    )
    return {
        "games": len(games),
        "plies": sum(game.ply_count for game in games),
        "results": dict(sorted(results.items())),
        "players": dict(players.most_common()),
        "fen_games": sum(game.start_fen is not None for game in games),
        "requested_diagrams": sum(len(game.find_diagrams()) for game in games),
    }


#: NAGs that turn a move into an exercise.
_BLUNDERS = frozenset({2, 4})
_MISTAKES = frozenset({6})


def _moves_with_position(moves: list[Move], fen: str) -> Iterator[tuple[Move, str]]:
    """Every move with the position it was played in, along its own line."""
    for move in moves:
        yield move, fen
        for variation in move.variations:
            yield from _moves_with_position(variation, fen)
        fen = move.fen_after


def _exercises(games: list[Game]) -> list[dict[str, Any]]:
    """Return positions explicitly marked as dubious/mistake/blunder."""
    return [
        {
            "game": game_index,
            "ply": move.ply,
            "fen_before": fen,
            "move": move.san,
            "nags": list(move.nags),
            "kind": "blunder" if _BLUNDERS.intersection(move.nags) else "mistake",
        }
        for game_index, game in enumerate(games, start=1)
        for move, fen in _moves_with_position(game.moves, game.start_fen or chess.STARTING_FEN)
        if (_BLUNDERS | _MISTAKES).intersection(move.nags)
    ]


# --------------------------------------------------------------------------
# Tools that read a PGN: ``(games, payload) -> result``; issues are added
# --------------------------------------------------------------------------


def _opening_row(game: Game) -> dict[str, str]:
    opening = classify_game(game)
    return {
        "eco": opening.code,
        "name": opening.name,
        "white": game.white,
        "black": game.black,
    }


def _theme_report(games: list[Game], _payload: dict[str, Any]) -> dict[str, Any]:
    return {
        "themes": [
            {"game": index, "themes": [theme.to_dict() for theme in collect_themes(game)]}
            for index, game in enumerate(games, start=1)
        ]
    }


#: Result -> what it is to White, and to Black.  An unfinished game is neither.
_OUTCOMES = {
    "1-0": ("wins", "losses"),
    "0-1": ("losses", "wins"),
    "1/2-1/2": ("draws", "draws"),
}


def _player_report(games: list[Game], _payload: dict[str, Any]) -> dict[str, Any]:
    rows: dict[str, dict[str, int]] = {}
    for game in games:
        outcomes = _OUTCOMES.get(game.result, (None, None))
        for player, outcome in zip((game.white, game.black), outcomes, strict=True):
            if not player or player in ("?", "-"):
                continue
            row = rows.setdefault(player, {"games": 0, "wins": 0, "draws": 0, "losses": 0})
            row["games"] += 1
            if outcome is not None:
                row[outcome] += 1
    return {"players": rows}


def _duplicate_games(games: list[Game], _payload: dict[str, Any]) -> dict[str, Any]:
    seen: dict[str, int] = {}
    duplicates = []
    for index, game in enumerate(games, start=1):
        first = seen.setdefault(game_to_pgn(game), index)
        if first != index:
            duplicates.append({"game": index, "same_as": first})
    return {"duplicates": duplicates}


def _export_anki(games: list[Game], _payload: dict[str, Any]) -> dict[str, Any]:
    return {
        "tsv": "\n".join(
            f"{e['fen_before']}\t{e['move']}\tGame {e['game']} ply {e['ply']}"
            for e in _exercises(games)
        )
    }


def _export_latex(games: list[Game], _payload: dict[str, Any]) -> dict[str, Any]:
    body = []
    for index, game in enumerate(games, start=1):
        body.append(f"\\section*{{Game {index}}}")
        body.append(f"\\textbf{{{_latex(game.white)} -- {_latex(game.black)}}}\\par")
        body.append(_latex(" ".join(move.san for move in game.moves)))
    lines = ["\\documentclass{article}", "\\begin{document}", *body, "\\end{document}", ""]
    return {"latex": "\n".join(lines)}


def _repertoire(games: list[Game], payload: dict[str, Any]) -> dict[str, Any]:
    player = str(payload.get("player", "")).casefold()
    return {
        "player": player,
        "repertoire": [
            _opening_row(game)
            for game in games
            if player in game.white.casefold() or player in game.black.casefold()
        ],
    }


def _book(games: list[Game], spec: BookSpec) -> dict[str, Any]:
    result = build(games, spec)
    return {"files": result.files, "diagram_count": result.diagram_count}


_PGN_TOOLS: dict[str, Callable[[list[Game], dict[str, Any]], dict[str, Any]]] = {
    "parse-pgn": lambda games, _: {"games": [game.to_dict() for game in games]},
    "book-statistics": lambda games, _: {"statistics": _statistics(games)},
    "generate-exercises": lambda games, _: {"exercises": _exercises(games)},
    "prepare-translation": lambda games, _: _book(
        [protect_game(game) for game in games], BookSpec(translation_mode=True, indexes=[])
    ),
    "finalize-translation": lambda games, _: _book(
        [restore_game(game) for game in games],
        BookSpec(diagram_mode="font", font_profile="chessmerida", indexes=[]),
    ),
    "build-book": lambda games, payload: _book(
        games, BookSpec.from_project(payload.get("spec") or {})
    ),
    "opening-report": lambda games, _: {"openings": [_opening_row(game) for game in games]},
    "theme-report": _theme_report,
    "player-report": _player_report,
    "duplicate-games": _duplicate_games,
    "export-anki": _export_anki,
    "export-latex": _export_latex,
    "export-pgn": lambda games, _: {"pgn": "\n".join(game_to_pgn(game) for game in games)},
    "repertoire-report": _repertoire,
}


# --------------------------------------------------------------------------
# Tools that do not read a PGN: ``payload -> result``
# --------------------------------------------------------------------------


def _render_diagram(payload: dict[str, Any]) -> dict[str, Any]:
    fen = str(payload.get("fen", ""))
    if str(payload.get("mode", "svg")) == "svg":
        return render_svg(fen, RenderOptions(**(payload.get("options") or {}))).to_dict()
    options = FontDiagramOptions(profile=str(payload.get("profile", "chessmerida")))
    return render_font_diagram(fen, options).to_dict()


def _external_ocr(_payload: dict[str, Any]) -> dict[str, Any]:
    from sigil_chess.vision.backends import EXTERNAL_SERVICES

    return {"services": [service.to_dict() for service in EXTERNAL_SERVICES]}


_OTHER_TOOLS: dict[str, Callable[[dict[str, Any]], dict[str, Any]]] = {
    "validate-fen": lambda payload: {
        "report": validate_fen(str(payload.get("fen", ""))).to_dict()
    },
    "render-diagram": _render_diagram,
    "external-ocr-handoff": _external_ocr,
}

#: Existing bridge endpoints remain the authority for operations that have
#: UI-specific payloads. Calling them here keeps tools, plugins and the
#: native layer on one JSON contract.
_BRIDGE_TOOLS = {
    "translate-notation": "translate_notation_json",
    "classify-game": "classify_game_json",
    "analyze-position": "engine_analyse_json",
    "analyze-game": "engine_analyse_game_json",
    "validate-book": "validate_book_json",
    "recognize-diagram": "read_diagram_json",
    "scan-diagrams": "scan_diagrams_json",
    "export-book": "export_book_json",
}


def run_tool(tool_id: str, payload: dict[str, Any]) -> dict[str, Any]:
    """Execute a registered tool and return JSON-serializable data."""
    if tool_id in _PGN_TOOLS:
        games, issues = _games(str(payload.get("text", "")))
        return {"issues": issues, **_PGN_TOOLS[tool_id](games, payload)}
    if tool_id in _OTHER_TOOLS:
        return _OTHER_TOOLS[tool_id](payload)
    if tool_id in _BRIDGE_TOOLS:
        from sigil_chess import bridge

        reply = getattr(bridge, _BRIDGE_TOOLS[tool_id])(json.dumps(payload, ensure_ascii=False))
        return json.loads(reply)
    raise ValueError(f"unknown tool {tool_id!r}")


_LATEX_ESCAPES = str.maketrans(
    {
        "\\": r"\textbackslash{}",
        "~": r"\textasciitilde{}",
        "^": r"\textasciicircum{}",
        **{char: "\\" + char for char in "&%#_{}$"},
    }
)


def _latex(value: str) -> str:
    return value.translate(_LATEX_ESCAPES)
