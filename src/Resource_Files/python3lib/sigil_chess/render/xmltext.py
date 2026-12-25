"""Text on its way into XHTML, SVG or the package document.

One escape for the whole package: every value that came out of somebody's PGN
passes through here.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from sigil_chess._core import call

__all__ = ["xml_escape"]


def xml_escape(text: str) -> str:
    """Escape *text* for element content or a double-quoted attribute."""
    return call("render.xml_escape", {"text": str(text)})
