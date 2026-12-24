#!/usr/bin/env python3
"""Build the three sample books and validate every one with epubcheck.

Phase 7, item 6. The acceptance criterion is "zero epubcheck errors in the three
sample books", so building them and checking them is one command rather than
two, and the exit code is the criterion.

    py -3 chessbook/tools/build_samples.py
    EPUBCHECK_JAR=/path/to/epubcheck.jar py -3 chessbook/tools/build_samples.py

Without ``EPUBCHECK_JAR`` the books are still written; the validation is
reported as **not run** rather than skipped in silence, because a criterion that
quietly does not execute looks exactly like a criterion that passes.

What the samples are, and what they are not
-------------------------------------------
None of the three attributes a game to a named player. Chess moves are facts,
but a *game score* attributed to two people is a historical record, and a
sample book that got a move order slightly wrong under real names would be
publishing a false one. So:

* **Openings** is theory — move orders, classified by the core rather than
  labelled by hand.
* **Endgames** is positions whose verdicts an engine confirmed, with the
  confirmed verdict as the caption. Five positions recalled from memory during
  the writing of this produced two wrong verdicts and one illegal board; that
  is why nothing here is named after a historical position.
* **Showcase** exercises the markup contract, with prose that says it is there
  to be set rather than believed.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src" / "Resource_Files" / "python3lib"))

from sigil_chess.core.pgn import read_pgn_file  # noqa: E402
from sigil_chess.layout.book import BookSpec, build  # noqa: E402
from sigil_chess.layout.epub import write_epub  # noqa: E402

SAMPLES = ROOT / "chessbook" / "samples"
DEFAULT_OUT = ROOT / "chessbook" / "samples" / "_built"


@dataclass
class Sample:
    """One book to build."""

    source: str
    filename: str
    options: dict = field(default_factory=dict)
    note: str = ""


BOOKS = [
    Sample(
        source="openings.pgn",
        filename="chessbook-sample-openings.epub",
        options={
            "title": "Opening Lines",
            "author": "ChessBook Studio",
            "template": "nic-yearbook",
            "classify_eco": "always",
            "indexes": ["openings", "positions", "games"],
            "auto_diagram_every": 6,
            "keep_source": True,
        },
        note="theory, classified by the core; the ECO code leads",
    ),
    Sample(
        source="endgames.pgn",
        filename="chessbook-sample-endgames.epub",
        options={
            "title": "Endgame Exercises",
            "author": "ChessBook Studio",
            "template": "puzzle-book",
            "indexes": ["endgames", "themes", "positions"],
            "auto_diagram_every": 0,
            "keep_source": True,
        },
        note="every verdict confirmed by an engine before it was written down",
    ),
    Sample(
        source="showcase.pgn",
        filename="chessbook-sample-showcase.epub",
        options={
            "title": "Typography Showcase",
            "author": "ChessBook Studio",
            "template": "nic-classic",
            "figurine": True,
            "indexes": ["games", "positions"],
            "auto_diagram_every": 0,
            "keep_source": True,
        },
        note="one of everything the markup contract defines",
    ),
]


def build_one(sample: Sample, out_dir: Path) -> tuple[Path, str]:
    """Build one book and write it as an EPUB. Returns the path and a summary."""
    report = read_pgn_file(SAMPLES / sample.source)
    if not report.games:
        raise SystemExit(f"{sample.source}: no games")

    result = build(report.games, BookSpec(**sample.options))
    target = out_dir / sample.filename

    write_epub(result.files, target)

    summary = (
        f"{result.game_count} game(s), {result.diagram_count} diagram(s) "
        f"from {result.unique_diagrams} position(s), "
        f"{target.stat().st_size / 1024:.0f} KB"
    )
    return target, summary


ERROR_RE = re.compile(r"^(ERROR|FATAL)", re.M)
WARNING_RE = re.compile(r"^WARNING", re.M)


def validate(path: Path, jar: str) -> tuple[int, int, str]:
    """Run epubcheck. Returns (errors, warnings, output)."""
    process = subprocess.run(
        ["java", "-jar", jar, "--failonwarnings", str(path)],
        capture_output=True, text=True, check=False,
    )
    output = process.stdout + process.stderr
    errors = len(ERROR_RE.findall(output))
    warnings = len(WARNING_RE.findall(output))
    if process.returncode and not (errors or warnings):
        errors = 1  # the validator itself failed, so nothing was validated
    return errors, warnings, output


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--jar", default=os.environ.get("EPUBCHECK_JAR", ""))
    arguments = parser.parse_args()

    arguments.out.mkdir(parents=True, exist_ok=True)
    print(f"Building into {arguments.out}\n")

    failed = False
    for sample in BOOKS:
        path, summary = build_one(sample, arguments.out)
        print(f"  {path.name}")
        print(f"      {summary}")
        print(f"      {sample.note}")

        if not arguments.jar:
            print("      [ ?? ] not validated -- set EPUBCHECK_JAR")
            failed = True
            continue

        errors, warnings, output = validate(path, arguments.jar)
        ok = errors == 0 and warnings == 0
        print(f"      [{'PASS' if ok else 'FAIL'}] "
              f"{errors} error(s), {warnings} warning(s)")
        if not ok:
            failed = True
            lines = output.splitlines()
            messages = [line for line in lines
                        if line.startswith(("ERROR", "FATAL", "WARNING"))]
            for line in messages or lines:
                print(f"          {line}")
        print()

    if failed:
        print("Not all three books are clean.")
        return 1
    print("All three sample books: 0 errors, 0 warnings.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
