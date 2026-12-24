#!/usr/bin/env python3
"""Build the template x mode x index matrix and run epubcheck over all of it.

The unit tests check that each document is well-formed XML and that nothing
dangles. That is not the same as being a valid EPUB: the OPF, the NAV, the
spine, the media types and a dozen packaging rules are outside what a parser
sees, and a book can be perfectly well-formed and refuse to open.

So this builds a book per combination and hands each one to epubcheck::

    export EPUBCHECK_JAR=~/tools/epubcheck-4.2.6/epubcheck.jar
    py -3 chessbook/tools/validate_matrix.py

Without the jar it still writes the books and says so, which is enough to check
one by hand. epubcheck 4.2.6 is the last release that runs on Java 8; 5.x needs
Java 11.

Exit status is non-zero if any book reports an error **or a warning** — the
Phase 3 criterion is zero of both, and a warning that nobody looks at is a
criterion nobody is holding.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import argparse
import copy
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src" / "Resource_Files" / "python3lib"))

from sigil_chess.core.pgn import read_pgn_file  # noqa: E402
from sigil_chess.layout.book import BookSpec, build  # noqa: E402
from sigil_chess.layout.epub import write_epub  # noqa: E402
from sigil_chess.layout.indexes import INDEX_KINDS  # noqa: E402
from sigil_chess.layout.templates import ChapterRule, available_templates  # noqa: E402

CORPUS = ROOT / "chessbook" / "tests" / "corpus" / "pgn"

ALL_INDEXES = list(INDEX_KINDS)

#: epubcheck prints one line per message, prefixed with its severity.
_MESSAGE = re.compile(r"^(ERROR|WARNING|FATAL)\b", re.MULTILINE)


def load_games():
    games = []
    for path in sorted(CORPUS.glob("0*.pgn")):
        games.extend(read_pgn_file(str(path)).games)
    if not games:
        raise SystemExit(f"no corpus PGN under {CORPUS}")
    return games


def matrix():
    """Every combination worth validating, as ``(label, BookSpec)``.

    Deliberately not the full cross product — that is 7x3x6x2 books to prove
    what a handful establish. Each row varies one axis from a known-good
    baseline, plus two rows that combine the awkward ones.
    """
    base = {
        "title": "ChessBook Matrix",
        "author": "ChessBook Studio",
        "auto_diagram_every": 6,
        "indexes": ALL_INDEXES,
    }

    rows = []
    for template in available_templates():
        rows.append((f"template-{template}", BookSpec(template=template, **base)))

    for mode in ("font", "font-with-svg-fallback"):
        rows.append((f"mode-{mode}", BookSpec(diagram_mode=mode, **base)))

    for language in ("pt", "de", "es", "fr"):
        rows.append(
            (f"notation-{language}", BookSpec(notation_language=language, **base))
        )

    rows.append(("no-figurine", BookSpec(figurine=False, **base)))
    # The Informator look embeds a second font, re-addressed so the notation's
    # own letters draw pieces. Both languages are checked because the subset is
    # built from the letters the book prints, not from a fixed set.
    rows.append(("figurine-font", BookSpec(figurine_font=True, **base)))
    rows.append(
        (
            "figurine-font-pt",
            BookSpec(figurine_font=True, notation_language="pt", **base),
        )
    )
    rows.append(("orientation-black", BookSpec(diagram_orientation="black", **base)))
    rows.append(("coordinates", BookSpec(diagram_coordinates=True, **base)))
    rows.append(("eco-always", BookSpec(classify_eco="always", **base)))
    rows.append(("clean-export", BookSpec(**{**base, "keep_source": False})))

    # Each index on its own, so a failure names the index that caused it.
    for kind in ALL_INDEXES:
        rows.append((f"index-{kind}", BookSpec(**{**base, "indexes": [kind]})))

    # The combinations most likely to interact badly.
    rows.append(
        (
            "chapters-by-event",
            BookSpec(chapters=ChapterRule(mode="header", header="Event"), **base),
        )
    )
    rows.append(
        (
            "yearbook-font-pt",
            BookSpec(
                **{
                    **base,
                    "template": "nic-yearbook",
                    "diagram_mode": "font-with-svg-fallback",
                    "notation_language": "pt",
                }
            ),
        )
    )
    return rows


def validate(jar: str, target: Path) -> tuple[int, int, str]:
    """Run epubcheck. Returns ``(errors, warnings, output)``."""
    finished = subprocess.run(
        ["java", "-jar", jar, "--quiet", str(target)],
        capture_output=True,
        text=True,
        check=False,
    )
    output = (finished.stdout or "") + (finished.stderr or "")
    severities = _MESSAGE.findall(output)
    errors = sum(1 for s in severities if s in ("ERROR", "FATAL"))
    warnings = severities.count("WARNING")
    if finished.returncode and not (errors or warnings):
        errors = 1  # the validator itself failed, so nothing was validated
    return errors, warnings, output


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--out", default="", help="where to keep the books (default: a temp dir)"
    )
    parser.add_argument(
        "--keep", action="store_true", help="do not delete the books afterwards"
    )
    args = parser.parse_args()

    jar = os.environ.get("EPUBCHECK_JAR", "")
    if jar and not Path(jar).is_file():
        print(f"EPUBCHECK_JAR points at {jar}, which is not a file.")
        jar = ""

    out = Path(args.out) if args.out else ROOT / "chessbook" / "dist" / "matrix"
    games = load_games()
    rows = matrix()

    print(f"{len(games)} games, {len(rows)} combinations")
    if not jar:
        print("EPUBCHECK_JAR is not set — books will be written but not validated.\n")

    failures = []
    for label, spec in rows:
        target = out / f"{label}.epub"
        result = build(copy.deepcopy(games), spec)
        write_epub(result.files, target)
        size = target.stat().st_size / 1024

        if not jar:
            print(f"  ---- {label:26} {size:7.1f} KB (not validated)")
            continue

        errors, warnings, output = validate(jar, target)
        ok = errors == 0 and warnings == 0
        mark = "PASS" if ok else "FAIL"
        print(
            f"  [{mark}] {label:26} {size:7.1f} KB  "
            f"{errors} error(s), {warnings} warning(s)"
        )
        if not ok:
            failures.append((label, output.strip()))

    if failures:
        print(f"\n{len(failures)} combination(s) failed:\n")
        for label, output in failures:
            print(f"--- {label} " + "-" * (60 - len(label)))
            print(output[:4000])
        return 1

    if jar:
        print(f"\nAll {len(rows)} combinations: 0 errors, 0 warnings.")
    # Unvalidated books stay: checking one by hand is all they are good for.
    if jar and not args.keep and not args.out:
        for path in out.glob("*.epub"):
            path.unlink()
        if out.is_dir() and not any(out.iterdir()):
            out.rmdir()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
