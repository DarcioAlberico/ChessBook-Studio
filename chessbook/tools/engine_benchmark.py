"""Measure a whole-game analysis run against a real engine.

The Phase 6 acceptance criterion is "analyse 40 moves at half a second each
without freezing the interface, cancellable". Two of those three are structural
and the tests cover them; the timing needs an engine, and this program does not
ship one. So the figure is measured here, on whatever engine the machine has,
and recorded in chessbook/ROADMAP.md with the engine named.

The number that matters is not the total. It is the **longest single step**:
the run is driven one position per turn of the interface's event loop, so the
window is unresponsive for exactly one step at a time and no longer. A total of
forty seconds with a worst step of half a second is a progress bar; the same
forty seconds in one call is a hang.

Usage::

    python chessbook/tools/engine_benchmark.py [engine-path] [--movetime 500]

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import argparse
import os
import statistics
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src" / "Resource_Files" / "python3lib"))

from sigil_chess.core.pgn import parse_pgn_text  # noqa: E402
from sigil_chess.engine import discovery, uci  # noqa: E402
from sigil_chess.engine.analysis import Thresholds, plan_game, review  # noqa: E402

#: Kasparov--Topalov, Wijk aan Zee 1999, trimmed to 40 moves. A real game with
#: a real collapse in it, so the assessment counts mean something; a quiet draw
#: would time the same and prove less.
GAME = """[Event "Hoogovens A Tournament"]
[Site "Wijk aan Zee NED"]
[Date "1999.01.20"]
[White "Kasparov, Garry"]
[Black "Topalov, Veselin"]
[Result "1-0"]

1. e4 d6 2. d4 Nf6 3. Nc3 g6 4. Be3 Bg7 5. Qd2 c6 6. f3 b5 7. Nge2 Nbd7
8. Bh6 Bxh6 9. Qxh6 Bb7 10. a3 e5 11. O-O-O Qe7 12. Kb1 a6 13. Nc1 O-O-O
14. Nb3 exd4 15. Rxd4 c5 16. Rd1 Nb6 17. g3 Kb8 18. Na5 Ba8 19. Bh3 d5
20. Qf4+ Ka7 21. Rhe1 d4 22. Nd5 Nbxd5 23. exd5 Qd6 24. Rxd4 cxd4 25. Re7+ Kb6
26. Qxd4+ Kxa5 27. b4+ Ka4 28. Qc3 Qxd5 29. Ra7 Bb7 30. Rxb7 Qc4 31. Qxf6 Kxa3
32. Qxa6+ Kxb4 33. c3+ Kxc3 34. Qa1+ Kd2 35. Qb2+ Kd1 36. Bf1 Rd2 37. Rd7 Rxd7
38. Bxc4 bxc4 39. Qxh8 Rd3 40. Qa8 c3 1-0
"""


def find_engine(explicit: str) -> tuple[str, list[str]]:
    """The engine to measure against, from the argument, the environment or
    discovery. Empty path when the machine has none."""
    if explicit:
        return explicit, []
    from_env = os.environ.get("CHESSBOOK_TEST_ENGINE", "")
    if from_env:
        return from_env, []
    found = discovery.best_engine()
    return (found.path, list(found.args)) if found else ("", [])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", nargs="?", default="", help="path to a UCI engine")
    parser.add_argument("--movetime", type=int, default=500,
                        help="milliseconds per position (default: 500)")
    parser.add_argument("--nodes", type=int, default=0,
                        help="node limit instead of a clock. A search bounded by "
                             "time is not reproducible -- the same engine on the "
                             "same position reaches a different depth on a busier "
                             "machine, so the verdicts move between runs while the "
                             "timings do not. Use this when comparing what the "
                             "engine *said* rather than how long it took.")
    parser.add_argument("--multipv", type=int, default=2,
                        help="lines per position; 2 is what the game dialog asks "
                             "for, because proving an only-move needs a second one")
    parser.add_argument("--threads", type=int, default=0)
    parser.add_argument("--hash", type=int, default=0, dest="hash_mb")
    parser.add_argument("--variations", action="store_true",
                        help="analyse variations as well as the main line")
    arguments = parser.parse_args()

    path, engine_args = find_engine(arguments.engine)
    if not path:
        print("No UCI engine found. Pass a path, set CHESSBOOK_TEST_ENGINE, or "
              "install one.", file=sys.stderr)
        return 2

    report = parse_pgn_text(GAME)
    if not report.games:
        print("The built-in game did not parse.", file=sys.stderr)
        return 3
    game = report.games[0]

    plan = plan_game(game, include_variations=arguments.variations)
    print(f"engine    {path}")
    print(f"game      {game.white} - {game.black}, {len(plan.moves)} plies")
    budget = (f"{arguments.nodes} nodes" if arguments.nodes
              else f"{arguments.movetime} ms")
    print(f"searches  {len(plan.positions)} positions "
          f"at {budget}, multipv {arguments.multipv}")
    print()

    options = uci.Options(path=path, args=engine_args, threads=arguments.threads,
                          hash_mb=arguments.hash_mb, multipv=arguments.multipv)
    limit = (uci.Limit(movetime_ms=0, nodes=arguments.nodes) if arguments.nodes
             else uci.Limit(movetime_ms=arguments.movetime))
    session = uci.session(options)

    evaluations: dict[str, dict] = {}
    steps: list[float] = []
    started = time.perf_counter()
    for index, fen in enumerate(plan.positions, start=1):
        step_started = time.perf_counter()
        analysis = session.analyse(fen, limit, multipv=arguments.multipv)
        steps.append(time.perf_counter() - step_started)
        evaluations[fen] = analysis
        if not analysis.get("ok"):
            print(f"the engine stopped at position {index}: {analysis.get('error')}",
                  file=sys.stderr)
            break
    total = time.perf_counter() - started
    session.close()

    if session.identity.get("name"):
        print(f"answered  {session.identity['name']}")

    # The first step carries the process start and the empty hash table, so it
    # is reported separately rather than dragging the worst case up on its own.
    warm = steps[1:] or steps
    print(f"total     {total:.1f} s")
    print(f"first     {steps[0] * 1000:.0f} ms  (process start and cold hash)")
    print(f"median    {statistics.median(warm) * 1000:.0f} ms")
    print(f"worst     {max(warm) * 1000:.0f} ms   <- how long the interface "
          f"would be unresponsive")
    print()

    result = review(game, plan, evaluations, Thresholds())
    summary = result.summary
    for side in ("white", "black"):
        counts = summary.get(side, {})
        print(f"{side:<6} {counts.get('blunder', 0)} blunders, "
              f"{counts.get('mistake', 0)} mistakes, "
              f"{counts.get('inaccuracy', 0)} inaccuracies, "
              f"average {counts.get('average_loss', 0):.1f}% lost")
    print()
    print(f"findings  {len(result.findings)}")
    for finding in result.findings[:8]:
        print(f"  [{finding.severity}] {finding.message}")
    print(f"diagrams  {len(result.diagrams)} suggested")
    for candidate in result.diagrams[:5]:
        print(f"  move {(candidate.ply + 1) // 2}: {candidate.reason} "
              f"({candidate.swing:.0f}%)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
