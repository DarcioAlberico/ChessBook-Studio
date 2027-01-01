"""The way into the compiled chess core, ``sigil_chess._native``.

The logic of this package is written in Rust, in ``chessbook/rust``. The modules
here declare the objects callers build and read, and forward the work:
``call("core.parse_fen", {"text": ...})`` runs one function of the core and
gives back plain values. Objects with a ``to_dict`` may be passed as they are.
``translate_run`` stands apart because it calls back, for every request, and so
do the services, the translation memory and the EPUB writer, which are not the
core's but of ``chessbook/rust/io``.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from pathlib import Path

try:
    from sigil_chess._native import (
        Memory,
        Model,
        Translator,
        bridge_call,
        call,
        ollama_models,
        translate_run,
        write_epub,
    )
except ImportError as exc:  # pragma: no cover - a broken installation
    raise ImportError(
        "the compiled chess core (sigil_chess._native) is missing or does not fit "
        f"this Python: {exc}. Build it with: python chessbook/tools/build_core.py"
    ) from exc

__all__ = [
    "Memory",
    "Model",
    "Translator",
    "bridge_call",
    "call",
    "ollama_models",
    "translate_run",
    "write_epub",
]

# The core has the font profiles in it, but ``available_profiles`` tells their files.
call("render.set_profile_dir", {"path": Path(__file__).parent / "render" / "profiles"})
