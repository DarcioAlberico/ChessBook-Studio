"""Check that native ChessBook sources are included in the CMake manifest."""

from __future__ import annotations

import re
import sys
from pathlib import Path


def main() -> int:
    root = Path(__file__).resolve().parents[2]
    cmake = (root / "src" / "CMakeLists.txt").read_text(encoding="utf-8")
    chess_dir = root / "src" / "Chess"

    # The CHESS_FILES block is intentionally explicit so IDEs and incremental
    # builds see every native file. Keep this check narrow: upstream files are
    # owned by Sigil and should not be reformatted or rewritten here.
    match = re.search(r"set\(\s*CHESS_FILES(?P<body>.*?)\n\s*\)", cmake, re.S)
    if match is None:
        print("CHESS_FILES não foi encontrado em src/CMakeLists.txt", file=sys.stderr)
        return 1

    manifest = set(re.findall(r"Chess/[A-Za-z0-9_.-]+", match.group("body")))
    expected = {
        f"Chess/{path.name}"
        for path in chess_dir.iterdir()
        if path.is_file() and path.suffix in {".cpp", ".h"}
    }
    missing = sorted(expected - manifest)
    stale = sorted(manifest - expected)

    if missing:
        print("Arquivos nativos ausentes no CHESS_FILES:", file=sys.stderr)
        print("\n".join(f"  {path}" for path in missing), file=sys.stderr)
    if stale:
        print("Entradas inexistentes no CHESS_FILES:", file=sys.stderr)
        print("\n".join(f"  {path}" for path in stale), file=sys.stderr)
    if missing or stale:
        return 1

    print(f"Manifesto nativo consistente: {len(expected)} arquivos.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
