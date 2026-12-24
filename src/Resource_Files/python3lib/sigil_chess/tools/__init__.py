"""User-facing ChessBook tools.

Tools are small, composable operations shared by the native UI, plugins and
automation. They are not Sigil plugins: a plugin is only one possible caller.
"""

from sigil_chess.tools.catalog import TOOL_CATALOG, run_tool, tool_catalog

__all__ = ["TOOL_CATALOG", "run_tool", "tool_catalog"]

