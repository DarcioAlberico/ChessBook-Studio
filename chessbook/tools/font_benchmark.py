#!/usr/bin/env python3
"""What subsetting a chess font actually saves — measured as the book ships it.

The Phase 2 criterion asked for a 70% reduction and the phase recorded 36-67%
against it. Both numbers weighed the subset font against the original font
*on disk*, and neither is what a reader downloads: fonts travel inside the
EPUB's zip, deflated. Compressing a small file and a large one does not shrink
them by the same fraction, so the honest comparison puts both through the
container first. That is what this tool measures.

It also answers the question the target implies — *could* 70% be reached? —
by subsetting down to the bare twenty-six square characters, fewer than any
real diagram uses, and reporting that as the floor.

Run against every profile whose font is installed on this machine::

    python chessbook/tools/font_benchmark.py
    python chessbook/tools/font_benchmark.py --profile chessmerida

Exit code is non-zero when a profile's font is installed but cannot be subset,
which is the regression worth failing on: not "the saving moved a point", but
"a font this program claims to support stopped working".

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import argparse
import io
import sys
import zipfile
from pathlib import Path

_CORE = Path(__file__).resolve().parents[2] / "src" / "Resource_Files" / "python3lib"
if str(_CORE) not in sys.path:
    sys.path.insert(0, str(_CORE))

from sigil_chess.render.fontembed import (  # noqa: E402
    find_font_file,
    profile_character_set,
    subset_font,
)
from sigil_chess.render.fontprofile import (  # noqa: E402
    available_profiles,
    load_profile,
)


def deflated_size(data: bytes) -> int:
    """The bytes this blob occupies inside a deflated zip entry.

    An EPUB is a zip and a font is a normal compressed entry in it, so this is
    the number that reaches a reader — not ``len(data)``.
    """
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        archive.writestr("f", data)
    return zipfile.ZipFile(io.BytesIO(buffer.getvalue())).infolist()[0].compress_size


def square_characters(profile) -> str:
    """The twenty-six board characters, with no frame at all.

    Not a shippable configuration — a diagram with no frame still needs one of
    these per square and most books want a frame besides. It exists to measure
    the floor: if even this does not reach a target, no character selection can.
    """
    used: set[str] = set()
    for shade in ("light", "dark"):
        used.update(profile.squares.get(shade, {}).values())
    return "".join(sorted(used))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--profile", action="append", help="measure only these profiles")
    parser.add_argument(
        "--target",
        type=float,
        default=0.70,
        help="saving the phase asked for, as a fraction (default 0.70)",
    )
    args = parser.parse_args(argv)

    wanted = args.profile or sorted(available_profiles())
    header = (
        f"{'profile':<20} {'original':>9} {'shipped':>8} {'saving':>7} "
        f"{'floor':>7}  chars"
    )
    print(header)
    print("-" * len(header))

    savings: list[float] = []
    floors: list[float] = []
    missing: list[str] = []
    broken: list[str] = []

    for identifier in wanted:
        profile = load_profile(identifier)
        path = find_font_file(profile)
        if path is None:
            missing.append(identifier)
            continue

        characters = profile_character_set(profile)
        try:
            shipped = subset_font(
                path, characters, symbol_encoded=profile.symbol_encoded
            )
            floor = subset_font(
                path, square_characters(profile), symbol_encoded=profile.symbol_encoded
            )
        except Exception as exc:  # report, do not abort the sweep
            broken.append(f"{identifier}: {type(exc).__name__}: {exc}")
            print(f"{identifier:<20} -- {type(exc).__name__}")
            continue

        original_z = deflated_size(path.read_bytes())
        saving = 1 - deflated_size(shipped.data) / original_z
        floor_saving = 1 - deflated_size(floor.data) / original_z
        savings.append(saving)
        floors.append(floor_saving)
        print(
            f"{identifier:<20} {original_z:9d} {deflated_size(shipped.data):8d} "
            f"{saving * 100:6.1f}% {floor_saving * 100:6.1f}%  {len(characters)}"
        )

    if not savings:
        print("\nNo profile's font is installed on this machine; nothing measured.")
        return 1 if broken else 0

    mean = sum(savings) / len(savings)
    print(
        f"\nshipped configuration: mean {mean * 100:.1f}%  "
        f"min {min(savings) * 100:.1f}%  max {max(savings) * 100:.1f}%  "
        f"(n={len(savings)})"
    )
    print(
        f"absolute floor       : mean {sum(floors) / len(floors) * 100:.1f}%  "
        f"min {min(floors) * 100:.1f}%  max {max(floors) * 100:.1f}%"
    )
    if missing:
        print(f"\nnot installed here, not measured: {', '.join(missing)}")

    reached = sum(1 for s in savings if s >= args.target)
    print(
        f"\nprofiles reaching the {args.target * 100:.0f}% target: "
        f"{reached}/{len(savings)}; best possible with any character set: "
        f"{sum(1 for s in floors if s >= args.target)}/{len(floors)}"
    )
    if max(floors) < args.target:
        print(
            f"The target is out of reach for every font measured: even the floor "
            f"tops out at {max(floors) * 100:.1f}%. A chess font keeps about "
            f"forty of a hundred glyphs and the kept ones carry the outline "
            f"weight, so the 70-90% that subsetting a text font gives does not "
            f"transfer. See chessbook/ROADMAP.md, Phase 2."
        )

    if broken:
        print("\nFAIL — installed fonts that could not be subset:")
        for line in broken:
            print(f"  {line}")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
