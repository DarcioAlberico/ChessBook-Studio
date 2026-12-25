"""The registry of ChessBook tools, and how to run one.

What each tool does is in ``chessbook/rust/core/src/tools.rs``.
"""

from __future__ import annotations

from dataclasses import asdict, dataclass
from typing import Any

from sigil_chess._core import call


@dataclass(frozen=True)
class Tool:
    id: str
    name: str
    category: str
    description: str

    def to_dict(self) -> dict[str, str]:
        return asdict(self)


TOOL_CATALOG = tuple(Tool(**entry) for entry in call("tools.catalog"))


def tool_catalog() -> list[dict[str, str]]:
    return [tool.to_dict() for tool in TOOL_CATALOG]


def run_tool(tool_id: str, payload: dict[str, Any]) -> dict[str, Any]:
    """Execute a registered tool and return JSON-serializable data."""
    return call("tools.run", {"id": tool_id, "payload": payload})
