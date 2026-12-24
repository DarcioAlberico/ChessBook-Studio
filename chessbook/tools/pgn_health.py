#!/usr/bin/env python3
"""Report the state of a folder full of PGN, and compare files against twins.

Two questions a collection raises that nothing else answers:

**Is this file sound?** The parser already reports illegal moves, unreadable
FENs, results that swallowed the next header, and movetext tokens that were
silently dropped. Run over a folder, that becomes a list of which books are
worth building from.

**Was this copy damaged?** A translated or re-exported copy sits beside its
original often enough to compare, and the comparison is unambiguous: same book,
more warnings, and usually *more games* -- because whatever broke the file broke
a line ending and split one game into two. A book with fifteen extra games did
not gain fifteen games.

    py -3 chessbook/tools/pgn_health.py "C:/PGN"
    py -3 chessbook/tools/pgn_health.py "C:/PGN" --pairs --max-mb 20

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import argparse
import collections
import contextlib
import io
import os
import re
import sys
import time
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src" / "Resource_Files" / "python3lib"))

from sigil_chess.core.pgn import read_pgn_file  # noqa: E402


def _speak_utf8() -> None:
    """Print file names, not the ones the console can spell.

    A real collection has ``Miłosz`` and ``Müller`` in it, and on Windows a
    redirected stdout defaults to cp1252: the sweep died a hundred files in on
    a Polish name after fifteen minutes of work. Nothing here is worth losing a
    run over, so unspellable characters are replaced rather than fatal.
    """
    for stream in (sys.stdout, sys.stderr):
        with contextlib.suppress(Exception):
            stream.reconfigure(encoding="utf-8", errors="replace")


_speak_utf8()

#: A copy's name, and the original it should be compared against. Covers the
#: suffixes people actually use for a translated or re-exported copy.
_TWIN_RE = re.compile(r"^(?P<stem>.*?)[-_ ]?(?:BR|br|Br|PT|pt|EN|en|copy|\(\d+\))\.pgn$")


@dataclass
class Health:
    """What one file looks like."""

    path: Path
    games: int = 0
    issues: int = 0
    by_code: dict = None
    seconds: float = 0.0
    error: str = ""

    @property
    def name(self) -> str:
        return self.path.name


def inspect(path: Path) -> Health:
    """Parse one file, counting what the parser complained about.

    python-chess writes its own grumbles to stderr as it goes; they are
    swallowed here because the structured issues are the report, and a
    thousand-file sweep that also prints the library's chatter is unreadable.
    """
    started = time.perf_counter()
    try:
        with contextlib.redirect_stderr(io.StringIO()):
            report = read_pgn_file(str(path))
    except Exception as exc:
        return Health(path, error=f"{type(exc).__name__}: {exc}",
                      seconds=time.perf_counter() - started)
    return Health(
        path=path,
        games=len(report.games),
        issues=len(report.issues),
        by_code=dict(collections.Counter(i.code for i in report.issues)),
        seconds=time.perf_counter() - started,
    )


def collect(folder: Path, max_bytes: int) -> dict[str, Path]:
    """Every .pgn under *folder* small enough to be worth it, by relative path."""
    found: dict[str, Path] = {}
    for root, _, files in os.walk(folder):
        for name in files:
            if not name.lower().endswith(".pgn"):
                continue
            path = Path(root) / name
            try:
                if max_bytes and path.stat().st_size > max_bytes:
                    continue
            except OSError:
                continue
            found[path.relative_to(folder).as_posix()] = path
    return found


def find_pairs(files: dict[str, Path]) -> list[tuple[Path, Path]]:
    """(original, copy) for every copy whose original is also here.

    The original beside the copy wins; failing that, the only file of that name
    anywhere. Two candidates elsewhere are a guess, so neither is taken.
    """
    by_name: dict[str, list[Path]] = collections.defaultdict(list)
    for path in files.values():
        by_name[path.name].append(path)

    pairs: list[tuple[Path, Path]] = []
    for key, path in sorted(files.items()):
        match = _TWIN_RE.match(path.name)
        if not match:
            continue
        name = match.group("stem").rstrip(" -_") + ".pgn"
        if name == path.name:
            continue
        original = files.get((Path(key).parent / name).as_posix())
        if original is None and len(by_name.get(name, ())) == 1:
            original = by_name[name][0]
        if original is not None:
            pairs.append((original, path))
    return pairs


def verdict(original: Health, copy: Health) -> str:
    """Which way the difference runs.

    Direction matters and the first version of this got it wrong: a file named
    ``… fixed + clean (2).pgn`` had 632 warnings in the "original" and none in
    the copy, and was reported as damaged. It is the repair. Telling somebody
    their good file is broken is worse than saying nothing.
    """
    if original.error or copy.error:
        return "unreadable"
    if copy.issues > original.issues:
        return "worse"
    if copy.issues < original.issues:
        return "cleaner"
    if copy.games != original.games:
        return "differs"
    return "same"


def report_pairs(pairs: list[tuple[Path, Path]]) -> int:
    print(f"{len(pairs)} pair(s) to compare\n")
    verdicts: dict[str, list[tuple[Health, Health]]] = collections.defaultdict(list)

    for original_path, copy_path in pairs:
        original = inspect(original_path)
        copy = inspect(copy_path)
        state = verdict(original, copy)
        verdicts[state].append((original, copy))
        mark = "" if state == "same" else f"  <-- {state}"
        print(f"  {copy.name[:58]:60} "
              f"original {original.games:5}g/{original.issues:4}w   "
              f"copy {copy.games:5}g/{copy.issues:4}w{mark}", flush=True)

    print()
    for state in ("same", "cleaner", "differs", "worse", "unreadable"):
        if verdicts[state]:
            print(f"  {len(verdicts[state]):4} {state}")
    print()

    worse = verdicts["worse"]
    if not worse:
        print("No copy is worse than its original.")
        return 0

    print(f"{len(worse)} copy(ies) carry more warnings than their original.\n")
    print("The ones that also gained games are the ones to distrust most: a book")
    print("does not grow games in translation, so a line ending was broken and a")
    print("game was split in two.\n")
    for original, copy in sorted(worse, key=lambda p: -(p[1].issues - p[0].issues)):
        extra = copy.games - original.games
        codes = ", ".join(f"{k.split('.')[-1]}={v}"
                          for k, v in sorted((copy.by_code or {}).items()))
        print(f"  {copy.name[:58]:60} "
              f"{extra:+d} game(s), {copy.issues - original.issues:+d} warning(s)"
              f"{'  [' + codes + ']' if codes else ''}")
    return 1


def report_folder(files: dict[str, Path], top: int) -> int:
    print(f"{len(files)} file(s)\n")
    results = [inspect(path) for path in files.values()]
    broken = [r for r in results if r.error]
    noisy = sorted((r for r in results if not r.error and r.issues),
                   key=lambda r: -r.issues)

    total_games = sum(r.games for r in results)
    total_issues = sum(r.issues for r in results)
    print(f"{total_games} game(s), {total_issues} warning(s), "
          f"{len(broken)} file(s) that would not open\n")

    if broken:
        print("Would not open:")
        for r in broken[:top]:
            print(f"  {r.name[:58]:60} {r.error[:60]}")
        print()

    if noisy:
        print(f"Noisiest {min(top, len(noisy))}:")
        for r in noisy[:top]:
            codes = ", ".join(f"{k.split('.')[-1]}={v}"
                              for k, v in sorted((r.by_code or {}).items()))
            print(f"  {r.name[:58]:60} {r.issues:5}w  {codes[:70]}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--pairs", action="store_true",
                        help="compare copies against their originals")
    parser.add_argument("--max-mb", type=float, default=20.0,
                        help="skip files larger than this (0 for no limit)")
    parser.add_argument("--top", type=int, default=25)
    arguments = parser.parse_args()

    if not arguments.folder.is_dir():
        print(f"not a folder: {arguments.folder}", file=sys.stderr)
        return 2

    files = collect(arguments.folder, int(arguments.max_mb * 1024 * 1024))
    if arguments.pairs:
        return report_pairs(find_pairs(files))
    return report_folder(files, arguments.top)


if __name__ == "__main__":
    sys.exit(main())
