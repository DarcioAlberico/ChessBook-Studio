#!/usr/bin/env python3
"""Execute ChessBook tools from a shell.

Examples:
    python chessbook/tools/chess_tools.py list
    python chessbook/tools/chess_tools.py run book-statistics --input games.pgn
    python chessbook/tools/chess_tools.py run render-diagram --json '{"fen":"..."}'
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src" / "Resource_Files" / "python3lib"))

from sigil_chess.engine.uci import close_session  # noqa: E402
from sigil_chess.tools import run_tool, tool_catalog  # noqa: E402


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="ChessBook Studio tools")
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("list", help="list available tools")

    run = sub.add_parser("run", help="execute one tool")
    run.add_argument("tool", help="tool id from the list command")
    run.add_argument("--input", type=Path, help="read PGN/text payload from a file")
    run.add_argument("--json", help="JSON payload")
    run.add_argument("--output", type=Path, help="write JSON result to a file")

    args = parser.parse_args(argv)
    if args.command == "list":
        result = {"tools": tool_catalog()}
    else:
        payload = json.loads(args.json or "{}")
        if args.input:
            payload.setdefault("text", args.input.read_text(encoding="utf-8"))
        try:
            result = run_tool(args.tool, payload)
        except Exception as error:  # CLI boundary: emit structured failure.
            result = {"ok": False, "error": f"{type(error).__name__}: {error}"}
        finally:
            # An engine left running keeps the process from ever exiting.
            close_session()

    serialized = json.dumps(result, ensure_ascii=False, indent=2, default=_json_default)
    if getattr(args, "output", None):
        args.output.write_text(serialized + "\n", encoding="utf-8")
    else:
        print(serialized)
    return 0 if result.get("ok", True) is not False else 1


def _json_default(value):
    if isinstance(value, bytes):
        return value.decode("utf-8", errors="replace")
    raise TypeError(f"not JSON serializable: {type(value).__name__}")


if __name__ == "__main__":
    raise SystemExit(main())

