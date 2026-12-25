"""The way into the compiled chess core, ``sigil_chess._native``.

The logic of this package is written in Rust, in ``chessbook/rust``. The modules
here declare the objects callers build and read, and forward the work:
``call("core.parse_fen", {"text": ...})`` runs one function of the core and
gives back plain values. Objects with a ``to_dict`` may be passed as they are.
``translate_run`` stands apart because it calls back, for every request.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from pathlib import Path

try:
    from sigil_chess._native import bridge_call, call, translate_run
except ImportError as exc:  # pragma: no cover - a broken installation
    raise ImportError(
        "the compiled chess core (sigil_chess._native) is missing or does not fit "
        f"this Python: {exc}. Build it with: python chessbook/tools/build_core.py"
    ) from exc

__all__ = ["bridge_call", "call", "translate_run"]

# The font profiles are data files of this package, and the core has to find them.
call("render.set_profile_dir", {"path": Path(__file__).parent / "render" / "profiles"})
