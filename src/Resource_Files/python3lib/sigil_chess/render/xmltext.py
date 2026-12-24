"""Text on its way into XHTML, SVG or the package document.

One escape for the whole package: every value that came out of somebody's PGN
passes through here.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import re

__all__ = ["xml_escape"]

#: What XML 1.0 cannot carry at all, escaped or not. PGN files do contain them
#: (a DOS end-of-file mark inside a comment is enough), and one is all it takes
#: for a whole chapter to stop parsing.
_FORBIDDEN_RE = re.compile("[\x00-\x08\x0b\x0c\x0e-\x1f\ud800-\udfff\ufffe\uffff]")


def xml_escape(text: str) -> str:
    """Escape *text* for element content or a double-quoted attribute."""
    return (
        _FORBIDDEN_RE.sub("", str(text))
        .replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace('"', "&quot;")
    )
