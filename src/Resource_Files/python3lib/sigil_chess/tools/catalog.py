"""Common registry and implementations for ChessBook tools."""

from __future__ import annotations

from collections import Counter
from dataclasses import asdict, dataclass
from typing import Any, Callable

from sigil_chess.core.game import Game
from sigil_chess.core.pgn import parse_pgn_text
from sigil_chess.core.pgn import game_to_pgn
from sigil_chess.core.eco import classify_game
from sigil_chess.core.themes import collect_themes
from sigil_chess.core.translation import restore_game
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


def _exercises(games: list[Game]) -> list[dict[str, Any]]:
    """Return positions explicitly marked as dubious/mistake/blunder."""
    exercises: list[dict[str, Any]] = []
    for game_index, game in enumerate(games, start=1):
        for move in game.all_moves():
            if not set(move.nags).intersection({2, 4, 6}):
                continue
            exercises.append({
                "game": game_index,
                "ply": move.ply,
                "fen_before": game.start_fen if move.ply == 1 else "",
                "move": move.san,
                "nags": list(move.nags),
                "kind": "blunder" if 2 in move.nags or 4 in move.nags else "mistake",
            })
    return exercises


def run_tool(tool_id: str, payload: dict[str, Any]) -> dict[str, Any]:
    """Execute a registered tool and return JSON-serializable data."""
    known = {tool.id for tool in TOOL_CATALOG}
    if tool_id not in known:
        raise ValueError(f"unknown tool {tool_id!r}")

    # Existing bridge endpoints remain the authority for operations that have
    # UI-specific payloads. Calling them here keeps tools, plugins and the
    # native layer on one JSON contract.
    bridge_tools = {
        "translate-notation": "translate_notation_json",
        "classify-game": "classify_game_json",
        "analyze-position": "engine_analyse_json",
        "analyze-game": "engine_analyse_game_json",
        "validate-book": "validate_book_json",
        "recognize-diagram": "read_diagram_json",
        "scan-diagrams": "scan_diagrams_json",
        "export-book": "export_book_json",
    }
    if tool_id in bridge_tools:
        import json
        from sigil_chess import bridge

        reply = getattr(bridge, bridge_tools[tool_id])(json.dumps(payload, ensure_ascii=False))
        return json.loads(reply)

    if tool_id == "external-ocr-handoff":
        from sigil_chess.vision.backends import EXTERNAL_SERVICES

        return {"services": [service.to_dict() for service in EXTERNAL_SERVICES]}

    if tool_id in {"opening-report", "theme-report", "player-report",
                   "duplicate-games", "export-anki", "export-latex",
                   "export-pgn", "repertoire-report"}:
        games, issues = _games(str(payload.get("text", "")))
        if tool_id == "opening-report":
            rows = []
            for game in games:
                opening = classify_game(game)
                rows.append({"eco": opening.code, "name": opening.name,
                             "white": game.white, "black": game.black})
            return {"issues": issues, "openings": rows}
        if tool_id == "theme-report":
            return {
                "issues": issues,
                "themes": [
                    {"game": index, "themes": [theme.to_dict() for theme in collect_themes(game)]}
                    for index, game in enumerate(games, start=1)
                ],
            }
        if tool_id == "player-report":
            rows: dict[str, dict[str, int]] = {}
            for game in games:
                for player, result in ((game.white, game.result),
                                       (game.black, _opposite_result(game.result))):
                    if not player or player in ("?", "-"):
                        continue
                    row = rows.setdefault(player, {"games": 0, "wins": 0, "draws": 0, "losses": 0})
                    row["games"] += 1
                    row[{"1-0": "wins", "0-1": "losses", "1/2-1/2": "draws"}.get(result, "losses")] += 1
            return {"issues": issues, "players": rows}
        if tool_id == "duplicate-games":
            seen: dict[str, int] = {}
            duplicates = []
            for index, game in enumerate(games, start=1):
                key = game_to_pgn(game)
                if key in seen:
                    duplicates.append({"game": index, "same_as": seen[key]})
                else:
                    seen[key] = index
            return {"issues": issues, "duplicates": duplicates}
        if tool_id == "export-pgn":
            return {"issues": issues, "pgn": "\n".join(game_to_pgn(game) for game in games)}
        if tool_id == "export-anki":
            rows = []
            for index, game in enumerate(games, start=1):
                positions = game.positions()
                for move in game.all_moves():
                    if not set(move.nags).intersection({2, 4, 6}):
                        continue
                    fen = positions[move.ply - 1] if move.ply - 1 < len(positions) else ""
                    rows.append(f"{fen}\t{move.san}\tGame {index} ply {move.ply}")
            return {"issues": issues, "tsv": "\n".join(rows)}
        if tool_id == "export-latex":
            body = []
            for index, game in enumerate(games, start=1):
                body.append(f"\\section*{{Game {index}}}")
                body.append(f"\\textbf{{{_latex(game.white)} -- {_latex(game.black)}}}\\par")
                body.append(_latex(" ".join(move.san for move in game.moves)))
            return {"issues": issues, "latex": "\\documentclass{article}\n\\begin{document}\n" + "\n".join(body) + "\n\\end{document}\n"}
        player = str(payload.get("player", "")).casefold()
        rows = []
        for game in games:
            if player and player not in game.white.casefold() and player not in game.black.casefold():
                continue
            opening = classify_game(game)
            rows.append({"eco": opening.code, "name": opening.name, "white": game.white, "black": game.black})
        return {"issues": issues, "player": player, "repertoire": rows}

    if tool_id == "validate-fen":
        from sigil_chess.core.fen import validate_fen
        return {"report": validate_fen(str(payload.get("fen", ""))).to_dict()}

    if tool_id == "render-diagram":
        fen = str(payload.get("fen", ""))
        mode = str(payload.get("mode", "svg"))
        if mode == "svg":
            result = render_svg(fen, RenderOptions(**(payload.get("options") or {})))
            return result.to_dict()
        result = render_font_diagram(
            fen, FontDiagramOptions(profile=str(payload.get("profile", "chessmerida")))
        )
        return result.to_dict()

    if tool_id in {"parse-pgn", "book-statistics", "generate-exercises"}:
        games, issues = _games(str(payload.get("text", "")))
        result: dict[str, Any] = {"issues": issues}
        if tool_id == "parse-pgn":
            result["games"] = [game.to_dict() for game in games]
        elif tool_id == "book-statistics":
            result["statistics"] = _statistics(games)
        else:
            result["exercises"] = _exercises(games)
        return result

    if tool_id == "prepare-translation":
        from sigil_chess.core.translation import protect_game
        games, issues = _games(str(payload.get("text", "")))
        spec = BookSpec(translation_mode=True, indexes=[])
        result = build([protect_game(game) for game in games], spec)
        return {"issues": issues, "files": result.files, "diagram_count": result.diagram_count}

    if tool_id == "finalize-translation":
        games, issues = _games(str(payload.get("text", "")))
        spec = BookSpec(diagram_mode="font", font_profile="chessmerida", indexes=[])
        result = build([restore_game(game) for game in games], spec)
        return {"issues": issues, "files": result.files, "diagram_count": result.diagram_count}

    games, issues = _games(str(payload.get("text", "")))
    spec = BookSpec.from_project(payload.get("spec") or {})
    result = build(games, spec)
    return {"issues": issues, "files": result.files, "diagram_count": result.diagram_count}


def _opposite_result(result: str) -> str:
    return {"1-0": "0-1", "0-1": "1-0"}.get(result, result)


def _latex(value: str) -> str:
    for source, target in (("\\", "\\textbackslash{}"), ("&", "\\&"), ("%", "\\%"),
                           ("#", "\\#"), ("_", "\\_"), ("{", "\\{"), ("}", "\\}")):
        value = value.replace(source, target)
    return value
