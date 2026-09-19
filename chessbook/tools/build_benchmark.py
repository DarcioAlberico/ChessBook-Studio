#!/usr/bin/env python3
"""Measure the build against the performance targets of SPEC §7.6.

    100 games / 250 diagrams   full build       < 30 s
    one game edited            incremental      <  2 s
    1000 games                 full build       <  5 min, < 1.5 GB

Run it::

    py -3 chessbook/tools/build_benchmark.py
    py -3 chessbook/tools/build_benchmark.py --games 1000 --scale

The corpus is generated rather than shipped, so the numbers are reproducible on
any machine without a large file in the repository. Each game is genuinely
distinct — its own move sequence, played out with python-chess from a seeded
PRNG — because a book of a hundred copies of one game would measure the diagram
deduplicator rather than the builder. Comments, NAGs and short variations are
laid on at the density an annotated collection has, since typesetting those is
most of the per-game cost.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import argparse
import copy
import gc
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src" / "Resource_Files" / "python3lib"))

import random  # noqa: E402

import chess  # noqa: E402

from sigil_chess.core.game import DiagramRequest, Game, Move  # noqa: E402
from sigil_chess.layout.book import BookSpec, build  # noqa: E402
from sigil_chess.layout.cache import BuildCache  # noqa: E402

TARGETS = {
    "full_100": 30.0,
    "incremental": 2.0,
    "full_1000": 300.0,
    "memory_mb": 1536.0,
}

#: An annotated collection is roughly this shape per game.
PLIES = 70
COMMENT_EVERY = 9
NAG_EVERY = 5
VARIATION_EVERY = 11
VARIATION_PLIES = 4

_COMMENT = (
    "White has the better structure here, and the plan of doubling on the "
    "open file suggests itself almost at once."
)


def synthesise(count: int, diagrams_per_game: float):
    """Generate *count* distinct annotated games.

    Distinct is the point. Every game gets its own move sequence from a PRNG
    seeded on its index, so a hundred games really do reach a few thousand
    different positions and the diagram renderer is measured rather than the
    deduplicator in front of it.
    """
    games = []
    for index in range(count):
        game = _synthetic_game(index)
        game.headers.update(
            {
                "Event": f"Test Tournament {index // 20 + 1}",
                "Site": "Benchmark",
                "Date": f"{2020 + index % 6}.0{index % 9 + 1}.15",
                "Round": str(index % 11 + 1),
                "White": f"Player {index % 37:02d}, A",
                "Black": f"Player {(index * 7 + 3) % 37:02d}, B",
                "Result": game.result,
                "WhiteElo": str(2400 + index % 200),
                "BlackElo": str(2400 + (index * 3) % 200),
                "Annotator": "Benchmark",
            }
        )
        _place_diagrams(game, diagrams_per_game, index)
        games.append(game)
    return games


def _synthetic_game(seed: int) -> Game:
    """One game of random legal moves, annotated like a book would annotate it."""
    rng = random.Random(seed * 2654435761 % (2**32))
    board = chess.Board()
    moves: list[Move] = []

    for ply in range(1, PLIES + 1):
        legal = list(board.legal_moves)
        if not legal:
            break
        chosen = rng.choice(legal)
        san = board.san(chosen)

        move = Move(san=san, uci=chosen.uci(), ply=ply)
        if ply % VARIATION_EVERY == 0:
            move.variations = [_variation(board, rng, ply)]
        board.push(chosen)
        move.fen_after = board.fen()
        if ply % NAG_EVERY == 0:
            move.nags = [rng.choice((1, 2, 5, 6, 14, 16, 18, 36, 40))]
        if ply % COMMENT_EVERY == 0:
            move.comment_after = _COMMENT
        moves.append(move)

    result = board.result(claim_draw=False) if board.is_game_over() else "1/2-1/2"
    return Game(moves=moves, result=result)


def _variation(board: chess.Board, rng: random.Random, ply: int) -> list[Move]:
    """A short alternative line branching from the position before the move."""
    branch = board.copy(stack=False)
    line: list[Move] = []
    for offset in range(VARIATION_PLIES):
        legal = list(branch.legal_moves)
        if not legal:
            break
        chosen = rng.choice(legal)
        san = branch.san(chosen)
        branch.push(chosen)
        line.append(
            Move(san=san, uci=chosen.uci(), fen_after=branch.fen(), ply=ply + offset)
        )
    return line


def _place_diagrams(game: Game, wanted: float, salt: int) -> None:
    """Spread diagrams through the main line at the requested density.

    A fractional density is honoured across games rather than truncated, so
    asking for 250 diagrams over 100 games gives 250 and not 200.
    """
    for move in game.moves:
        move.diagram = None
    if wanted <= 0 or not game.moves:
        return
    # Deterministic rounding across the book: game *n* gets the difference of
    # two running totals, so 2.5 per game over 100 games really is 250.
    target = int((salt + 1) * wanted) - int(salt * wanted)
    target = max(0, min(target, len(game.moves)))
    if not target:
        return
    step = max(1, len(game.moves) // target)
    for position in range(target):
        index = (position * step + salt) % len(game.moves)
        game.moves[index].diagram = DiagramRequest(origin="manual")


def peak_memory_mb() -> float:
    """Peak resident memory in MB, or 0 where the platform will not say.

    A zero here is not "no memory used" -- it is "not measured", and the caller
    has to say so out loud. See the note in :func:`run`.
    """
    if sys.platform.startswith("win"):
        return _peak_memory_windows()
    try:
        import resource

        peak = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
        # Linux reports KB, macOS bytes.
        return peak / 1024 if sys.platform != "darwin" else peak / (1024 * 1024)
    except Exception:
        return 0.0


def _peak_memory_windows() -> float:
    """PeakWorkingSetSize for this process.

    The declarations matter. Without ``restype`` on ``GetCurrentProcess``,
    ctypes takes the return value as a 32-bit int and truncates the 64-bit
    pseudo-handle; the call then fails, returns FALSE, and the counters stay
    zero. That is how the 1.5 GB target in SPEC section 7.6 went unmeasured on
    Windows without anybody noticing -- the failure looked exactly like "this
    platform does not report memory".
    """
    try:
        import ctypes
        import ctypes.wintypes

        class Counters(ctypes.Structure):
            _fields_ = [
                ("cb", ctypes.wintypes.DWORD),
                ("PageFaultCount", ctypes.wintypes.DWORD),
                ("PeakWorkingSetSize", ctypes.c_size_t),
                ("WorkingSetSize", ctypes.c_size_t),
                ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
                ("QuotaPagedPoolUsage", ctypes.c_size_t),
                ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
                ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                ("PagefileUsage", ctypes.c_size_t),
                ("PeakPagefileUsage", ctypes.c_size_t),
            ]

        kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
        psapi = ctypes.WinDLL("psapi", use_last_error=True)
        kernel32.GetCurrentProcess.restype = ctypes.c_void_p
        psapi.GetProcessMemoryInfo.argtypes = [
            ctypes.c_void_p, ctypes.POINTER(Counters), ctypes.wintypes.DWORD
        ]
        psapi.GetProcessMemoryInfo.restype = ctypes.wintypes.BOOL

        counters = Counters()
        counters.cb = ctypes.sizeof(counters)
        if psapi.GetProcessMemoryInfo(
            kernel32.GetCurrentProcess(), ctypes.byref(counters), counters.cb
        ):
            return counters.PeakWorkingSetSize / (1024 * 1024)
    except Exception:
        pass
    return 0.0


def report(label: str, seconds: float, target: float, extra: str = "") -> bool:
    ok = seconds <= target
    mark = "PASS" if ok else "FAIL"
    print(f"  [{mark}] {label:34} {seconds:7.2f} s  (target {target:.0f} s) {extra}")
    return ok


def run(game_count: int, diagram_total: int, spec: BookSpec) -> bool:
    density = diagram_total / max(1, game_count)
    print(f"\n{game_count} games, ~{diagram_total} diagrams, template {spec.template}")
    games = synthesise(game_count, density)
    gc.collect()

    started = time.perf_counter()
    book = build(copy.deepcopy(games), spec)
    full = time.perf_counter() - started
    detail = (
        f"{book.diagram_count} diagrams "
        f"({book.unique_diagrams} unique), {book.total_bytes / 1e6:.1f} MB"
    )
    target = TARGETS["full_1000"] if game_count > 500 else TARGETS["full_100"]
    passed = report("full build", full, target, detail)

    # Warm the cache, then edit exactly one game and rebuild.
    cache = BuildCache()
    warm = copy.deepcopy(games)
    build(warm, spec, cache=cache)

    edited = copy.deepcopy(games)
    edited[len(edited) // 2].headers["Annotator"] = "Changed"
    gc.collect()
    started = time.perf_counter()
    rebuilt = build(edited, spec, cache=cache)
    incremental = time.perf_counter() - started
    passed &= report(
        "incremental rebuild (1 edited)",
        incremental,
        TARGETS["incremental"],
        f"{rebuilt.reused_games}/{game_count} games reused",
    )

    # A target that cannot be measured is reported as unmeasured, not skipped.
    # It was skipped for months on Windows because a broken ctypes declaration
    # returned zero and zero read as "this platform does not say" -- which is
    # indistinguishable from a passing build if nobody prints a line.
    memory = peak_memory_mb()
    if memory:
        ok = memory <= TARGETS["memory_mb"]
        print(
            f"  [{'PASS' if ok else 'FAIL'}] {'peak memory':34} "
            f"{memory:7.0f} MB (target {TARGETS['memory_mb']:.0f} MB)"
        )
        passed &= ok
    else:
        print(
            f"  [ ?? ] {'peak memory':34} "
            f"     -- not measured on this platform "
            f"(target {TARGETS['memory_mb']:.0f} MB)"
        )
    return passed


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--games", type=int, default=100)
    parser.add_argument("--diagrams", type=int, default=250)
    parser.add_argument("--template", default="nic-classic")
    parser.add_argument(
        "--mode", default="svg", help="diagram mode: svg, font, font-with-svg-fallback"
    )
    parser.add_argument(
        "--scale",
        action="store_true",
        help="also run the 1000-game case from SPEC §7.6",
    )
    args = parser.parse_args()

    spec = BookSpec(
        title="Benchmark",
        template=args.template,
        diagram_mode=args.mode,
        indexes=["players", "openings", "games", "endgames", "themes", "positions"],
        keep_source=True,
    )

    print("ChessBook build benchmark — targets from SPEC §7.6")
    passed = run(args.games, args.diagrams, spec)
    if args.scale:
        passed &= run(1000, 2500, spec)

    print("\n" + ("All targets met." if passed else "Some targets missed."))
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
