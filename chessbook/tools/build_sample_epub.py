#!/usr/bin/env python3
"""Build a sample EPUB from the test corpus and, if possible, validate it.

The layout tests check structure; this checks the thing a reader opens. Run it
after touching anything in ``layout/`` or ``render/``.

    python chessbook/tools/build_sample_epub.py out.epub

Validation needs epubcheck. Point ``EPUBCHECK_JAR`` at the jar to have it run
automatically; without it the book is still written and can be checked by hand.
epubcheck 4.2.6 is the last release that runs on Java 8; 5.x needs Java 11.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src" / "Resource_Files" / "python3lib"))

from sigil_chess.core.pgn import read_pgn_file  # noqa: E402
from sigil_chess.layout import BookOptions, build_book  # noqa: E402
from sigil_chess.layout.epub import write_epub  # noqa: E402

CORPUS = ROOT / "chessbook" / "tests" / "corpus" / "pgn"


def validate(target: Path) -> int:
    jar = os.environ.get("EPUBCHECK_JAR")
    if not jar or not Path(jar).is_file():
        print("\nEPUBCHECK_JAR is not set, so the book was not validated.")
        return 0

    print(f"\nValidating with {jar}")
    finished = subprocess.run(
        ["java", "-jar", jar, str(target)],
        capture_output=True,
        text=True,
        check=False,
    )
    print(finished.stdout or finished.stderr)
    return finished.returncode


def main() -> int:
    target = Path(sys.argv[1] if len(sys.argv) > 1 else "sample.epub")

    games = []
    for path in sorted(CORPUS.glob("0*.pgn")):
        games.extend(read_pgn_file(str(path)).games)

    result = build_book(
        games,
        BookOptions(
            title="ChessBook Studio Sample",
            author="ChessBook Studio",
            auto_diagram_every=6,
        ),
    )
    write_epub(result.files, target)

    print(
        f"{target}: {result.game_count} game(s), {result.diagram_count} diagram(s) "
        f"from {result.unique_diagrams} unique position(s), "
        f"{target.stat().st_size / 1024:.1f} KB"
    )
    return validate(target)


if __name__ == "__main__":
    raise SystemExit(main())
