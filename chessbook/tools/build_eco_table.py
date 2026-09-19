#!/usr/bin/env python3
"""Regenerate the ECO table in ``core/eco.py`` from the lichess data set.

The table was hand-written and covered 151 of the ~500 codes. Writing the rest
by hand was the wrong move: a wrong *move sequence* fails loudly in the test
suite, but a wrong *code attributed to a right sequence* fails silently and
misclassifies every book built with it. Recalled codes are exactly the kind of
thing that looks right and is not.

So the table is generated from `lichess-org/chess-openings
<https://github.com/lichess-org/chess-openings>`_, which is a curated,
machine-validated data set released under CC0 — public domain, so compatible
with this project's GPLv3.

**One entry per code.** The source has ~3,500 named sub-lines; the table wants
the position where each code *begins*, which is the shortest line carrying it.
That is what makes classification by ancestor work: a game deeper than any
entry still matches the code it passed through.

Usage::

    curl -sSLO https://raw.githubusercontent.com/lichess-org/chess-openings/master/{a,b,c,d,e}.tsv
    py -3 chessbook/tools/build_eco_table.py ~/tools     # dir holding eco-*.tsv or *.tsv

It prints the table body to stdout; paste it into ``core/eco.py``. Generating
into a file the repository tracks, rather than fetching at runtime, keeps the
build offline and keeps the data reviewable in a diff.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src" / "Resource_Files" / "python3lib"))

import chess  # noqa: E402

VOLUMES = {
    "A": "flank openings and Indian defences without an early ...d5",
    "B": "semi-open games other than the French",
    "C": "the French, and 1.e4 e5",
    "D": "closed and semi-closed queen's pawn games",
    "E": "Indian defences with ...e6",
}

#: Move numbers and result tokens in the source PGN field.
_NUMBER = re.compile(r"\d+\.+")


def read_rows(directory: Path):
    """Yield ``(code, name, [san, ...])`` from the TSV files."""
    files = sorted(directory.glob("eco-?.tsv")) or sorted(directory.glob("?.tsv"))
    if not files:
        raise SystemExit(f"no volume TSV found in {directory}")
    for path in files:
        with path.open(encoding="utf-8") as handle:
            header = next(handle).rstrip("\n").split("\t")
            if header[:3] != ["eco", "name", "pgn"]:
                raise SystemExit(f"{path}: unexpected columns {header}")
            for line in handle:
                parts = line.rstrip("\n").split("\t")
                if len(parts) < 3:
                    continue
                code, name, pgn = parts[0], parts[1], parts[2]
                moves = [t for t in _NUMBER.sub(" ", pgn).split() if t not in ("*",)]
                yield code, name, moves


def collect(rows):
    """``code -> (shortest line, every name the source gives that code)``.

    Ties break on the name, so regenerating from the same data gives the same
    table and the diff stays reviewable.
    """
    best: dict[str, tuple[int, str, list[str]]] = {}
    names: dict[str, list[str]] = {}
    for code, name, moves in rows:
        candidate = (len(moves), name, moves)
        if code not in best or candidate[:2] < best[code][:2]:
            best[code] = candidate
        names.setdefault(code, []).append(name)
    return {
        code: (name, moves, names[code])
        for code, (_n, name, moves) in best.items()
    }


def disambiguate(collected):
    """Give every code a label a reader can tell apart from its neighbours.

    The source names its *shortest* line for a code generically — B90 and B94
    are both "Najdorf Variation", E24 through E29 are all "Sämisch" — because
    what distinguishes them lives in the sub-lines. An index of openings where
    a third of the entries share a label is not an index, so where the short
    name collides a longer one from the same code is borrowed.

    Only the label moves. The move sequence stays the shortest one, because
    that is where the code actually begins and it is what classification needs.
    """
    labels: dict[str, str] = {}
    taken: dict[str, str] = {}

    # Shortest lines first, so the plainest code keeps the plainest name and
    # the ones that need a qualifier are the deeper ones.
    order = sorted(collected, key=lambda c: (len(collected[c][1]), c))
    for code in order:
        preferred, _moves, every = collected[code]
        candidates = [preferred, *sorted(set(every) - {preferred}, key=len)]
        for candidate in candidates:
            label = tidy(candidate)
            if label and label not in taken:
                labels[code], taken[label] = label, code
                break
        else:
            # Every name this code has is spoken for. The code prints beside
            # the label in the index, so this is legible, just not ideal.
            labels[code] = tidy(preferred)
    return {code: (labels[code], collected[code][1]) for code in collected}


def verify(code: str, name: str, moves: list[str]) -> None:
    """Replay the line; a source row that will not play is a bug worth stopping for."""
    board = chess.Board()
    for san in moves:
        try:
            board.push_san(san)
        except ValueError as exc:
            raise SystemExit(f"{code} {name}: {san!r} is illegal ({exc})") from None


#: Words the source repeats on nearly every row and that carry no information
#: in an index where every entry is an opening. ``Opening`` is kept, because
#: "Bird Opening" reads as a name and "Bird" does not.
_NOISE = re.compile(r"\s+(Variation|Defense|Defence|System)\b")


def tidy(name: str) -> str:
    """Trim the source's naming to what a book index prints.

    The data set writes ``Sicilian Defense: Najdorf Variation``; an index column
    forty characters wide wants ``Sicilian, Najdorf``. Only boilerplate goes —
    the distinguishing part of a name is never dropped, so two codes never
    collapse onto the same label.
    """
    name = name.replace(":", ",")
    name = _NOISE.sub("", name)
    name = re.sub(r"\s+,", ",", name)          # "Symmetrical , Anti-Benoni"
    name = re.sub(r",\s*(?=,)", "", name)      # collapse ", ,"
    name = re.sub(r"\s{2,}", " ", name)
    return name.strip(" ,")


def emit(table: dict[str, tuple[str, list[str]]]) -> None:
    print("ECO_LINES: tuple[tuple[str, str, str], ...] = (")
    for letter, description in VOLUMES.items():
        codes = sorted(c for c in table if c.startswith(letter))
        rule = "-" * max(4, 66 - len(letter) - len(description))
        print(f"    # -- {letter}: {description} {rule}")
        for code in codes:
            label, moves = table[code]
            verify(code, label, moves)
            print(f'    ("{code}", "{label}", "{" ".join(moves)}"),')
    print(")")


def main() -> int:
    # Opening names carry accents — Grünfeld, Réti, Alekhine's Ukrainian — and
    # a Windows console defaults to cp1252, which mangles them into the file.
    # The table is source code; it is UTF-8 whatever the terminal thinks.
    sys.stdout.reconfigure(encoding="utf-8")

    directory = Path(sys.argv[1] if len(sys.argv) > 1 else ".").expanduser()
    table = disambiguate(collect(read_rows(directory)))
    labels = [label for label, _moves in table.values()]
    repeated = len(labels) - len(set(labels))
    if repeated:
        print(f"# {repeated} label(s) still shared", file=sys.stderr)
    missing = [
        f"{letter}{n:02d}"
        for letter in VOLUMES
        for n in range(100)
        if f"{letter}{n:02d}" not in table
    ]
    if missing:
        print(f"# WARNING: {len(missing)} codes absent: {missing}", file=sys.stderr)
    print(f"# {len(table)} codes", file=sys.stderr)
    emit(table)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
