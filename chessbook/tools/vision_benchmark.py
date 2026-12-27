#!/usr/bin/env python3
"""Measure how well the diagram recogniser actually works.

Builds a labelled corpus by rendering known positions, then reads each one back
and compares. Rendering the corpus rather than collecting one means the labels
are exact and the whole thing regenerates in seconds — and it directly measures
the case that matters most in practice, reworking a book whose diagrams this
project or a chess font produced.

    python chessbook/tools/vision_benchmark.py
    python chessbook/tools/vision_benchmark.py --positions 40 --verbose

Scenarios follow chessbook/SPEC.md §6.6: crisp digital output, a smaller
rendering standing in for a PDF page, and two degraded ones standing in for
scans at 300 and 150 dpi.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import argparse
import io
import random
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src" / "Resource_Files" / "python3lib"))

import chess  # noqa: E402
from PIL import Image, ImageDraw, ImageFilter, ImageFont  # noqa: E402

from sigil_chess.core.fen import placement_of  # noqa: E402
from sigil_chess.render.fontembed import find_font_file  # noqa: E402
from sigil_chess.render.fontprofile import load_profile  # noqa: E402
from sigil_chess.render.svg import RenderOptions, render_svg  # noqa: E402
from sigil_chess.vision import detect_fen  # noqa: E402

try:
    import cairosvg
except ImportError:  # pragma: no cover
    cairosvg = None


@dataclass
class Scenario:
    """One way a diagram might reach us."""

    name: str
    size: int
    blur: float = 0.0
    noise: int = 0
    jpeg_quality: int = 0
    target_square: float = 0.99
    target_board: float = 0.92


SCENARIOS = (
    Scenario("digital screenshot", 400, target_square=0.999, target_board=0.99),
    Scenario("PDF page", 260, target_square=0.995, target_board=0.97),
    Scenario("scan 300 dpi", 220, blur=0.6, noise=6, jpeg_quality=85,
             target_square=0.99, target_board=0.92),
    Scenario("scan 150 dpi", 150, blur=1.1, noise=12, jpeg_quality=60,
             target_square=0.96, target_board=0.70),
)


@dataclass
class Tally:
    squares_right: int = 0
    squares_total: int = 0
    boards_right: int = 0
    boards_total: int = 0
    failures: list[str] = field(default_factory=list)

    @property
    def square_rate(self) -> float:
        return self.squares_right / self.squares_total if self.squares_total else 0.0

    @property
    def board_rate(self) -> float:
        return self.boards_right / self.boards_total if self.boards_total else 0.0


def sample_positions(count: int, seed: int = 11) -> list[str]:
    """Positions from random legal play, plus the two that matter most."""
    random.seed(seed)
    found = [chess.Board().fen(), "8/8/8/4k3/8/8/4P3/4K3 w - - 0 1"]
    board = chess.Board()
    while len(found) < count:
        moves = list(board.legal_moves)
        if not moves:
            board = chess.Board()
            continue
        board.push(random.choice(moves))
        if board.fullmove_number > 2:
            found.append(board.fen())
        if board.fullmove_number > 40:
            board = chess.Board()
    return found[:count]


def render_vector(fen: str, size: int, mode: str = "L", **options) -> Image.Image:
    settings = {"border": "none", "side_to_move": "none"}
    settings.update(options)
    svg = render_svg(fen, RenderOptions(**settings)).svg
    png = cairosvg.svg2png(
        bytestring=svg.encode("utf-8"),
        output_width=size,
        # Height left to follow the width: a diagram with coordinates or a
        # side-to-move marker is not square, and forcing it into a square would
        # stretch it into something no book contains.
        background_color="white",
    )
    return Image.open(io.BytesIO(png)).convert(mode)


#: How a printed diagram is actually dressed. Every one of these read as zero
#: whole boards before the grid fit went in — the board was found close enough
#: to look right and was out by a fraction of a square, which accumulates
#: across eight files until the position comes back scrambled. They are
#: measured here so that never becomes true again quietly.
DECORATIONS = (
    ("plain", {}),
    ("thin border", {"border": "thin"}),
    ("double border", {"border": "double"}),
    ("coordinates", {"coordinates": True}),
    ("coordinates + border", {"coordinates": True, "border": "thin"}),
    ("side-to-move marker", {"side_to_move": "marker"}),
    ("black at the bottom", {"orientation": "black", "coordinates": True}),
)

#: Whole diagrams that must come back exactly right. These are clean
#: renderings, so anything short of all of them is a geometry bug.
DECORATION_TARGET = 0.95


#: Colours no diagram uses, so that the dark squares can be told from the rest.
KEY = "#00FF00"


def render_hatched(
    fen: str,
    size: int,
    *,
    slope: tuple[float, float] = (1.0, 1.0),
    lines: float = 7.0,
    is_continuous: bool = False,
    is_framed: bool = True,
    **options,
) -> Image.Image:
    """A diagram whose dark squares are drawn with lines on white paper.

    `lines` is how many of them cross a square, going the way `slope` says. They
    start again in every square, as in a chess font, or run on across the whole
    board, as a drawing program does it. The frame is a thin line and a thick
    one, both of them outside the squares.
    """
    import numpy as np

    settings = {"light": "#FFFFFF", "dark": KEY, "coordinates": True}
    settings.update(options)
    # Room for the frame on the sides that have no coordinates.
    drawn = render_vector(fen, size - size // 40, mode="RGB", **settings)
    picture = Image.new("RGB", (size, size), "white")
    picture.paste(drawn, (0, size - drawn.height))
    red, green, blue = np.moveaxis(np.asarray(picture, dtype=float), 2, 0)
    # Where a piece meets its square a pixel holds a share of each.
    share = (green - np.maximum(red, blue)) / 255
    rows, columns = np.nonzero(share > 0.5)
    (top, left), (bottom, right) = (rows.min(), columns.min()), (rows.max(), columns.max())
    square = (bottom - top + 1) / 8, (right - left + 1) / 8

    fine = 4  # drawn larger and averaged, so that the lines have soft edges
    y, x = np.mgrid[0:picture.height * fine, 0:picture.width * fine] / fine
    y, x = (y - top) / square[0], (x - left) / square[1]
    if not is_continuous:
        y, x = y % 1, x % 1
    length = (slope[0] ** 2 + slope[1] ** 2) ** 0.5
    is_paper = ((x * slope[0] + y * slope[1]) / length * lines) % 1 > 0.33
    paper = is_paper.reshape(picture.height, fine, picture.width, fine).mean(axis=(1, 3)) * 255

    level = np.where(share > 0, np.maximum(red, blue) + share * paper, red)
    hatched = Image.fromarray(np.clip(level, 0, 255).astype("uint8"))
    if is_framed:
        draw = ImageDraw.Draw(hatched)
        thick = max(1, size // 200)
        for away, width in ((1, 1), (2 + 2 * thick, thick)):
            draw.rectangle((left - away, top - away, right + away, bottom + away), None, 0, width)
    return hatched


#: Hatching as it is found in print: a font's, a drawing program's, and lines
#: the other way.
HATCHINGS = (
    ("hatched squares", {}),
    ("hatched, continuous", {"is_continuous": True, "lines": 6.3}),
    ("hatched, falling", {"slope": (1.0, -1.0), "lines": 5.0}),
)


def render_with_font(fen: str, size: int, profile_id: str) -> Image.Image | None:
    """Render a diagram the way a chess font would set it."""
    from sigil_chess.render.fontdiag import FontDiagramOptions, render_font_diagram

    profile = load_profile(profile_id)
    path = find_font_file(profile)
    if path is None:
        return None

    rows = render_font_diagram(
        fen, FontDiagramOptions(profile=profile_id, border="none")
    ).rows
    point = max(8, size // 8)
    font = (
        ImageFont.truetype(str(path), point, encoding="symb")
        if profile.symbol_encoded
        else ImageFont.truetype(str(path), point)
    )
    ascent, descent = font.getmetrics()
    line_height = ascent + descent
    width = round(font.getlength(rows[0]))

    image = Image.new("L", (width, line_height * 8), 255)
    draw = ImageDraw.Draw(image)
    for index, row in enumerate(rows):
        draw.text((0, index * line_height), row, font=font, fill=0)
    return image


def degrade(image: Image.Image, scenario: Scenario, seed: int = 0) -> Image.Image:
    """Make a clean rendering look like something that came off a scanner.

    The grain is drawn from a seeded generator, so a given position in a given
    scenario is degraded the same way on every run. Without that the score
    moves by ten points between runs on the same code, and a target that swings
    that far cannot be a build gate — it would fail on a good day's bad luck
    and pass a real regression on a lucky one.
    """
    out = image
    if scenario.blur:
        out = out.filter(ImageFilter.GaussianBlur(scenario.blur))
    if scenario.noise:
        import numpy as np

        rng = np.random.default_rng(seed)
        array = np.asarray(out, dtype=float)
        array += rng.normal(0, scenario.noise, array.shape)
        out = Image.fromarray(np.clip(array, 0, 255).astype("uint8"))
    if scenario.jpeg_quality:
        buffer = io.BytesIO()
        out.convert("L").save(buffer, "JPEG", quality=scenario.jpeg_quality)
        buffer.seek(0)
        out = Image.open(buffer).convert("L")
    return out


def compare(expected_fen: str, detected) -> tuple[int, bool]:
    """Count squares read correctly, and whether the whole board was right."""
    expected = chess.Board(expected_fen)
    if not detected.ok:
        return 0, False
    try:
        actual = chess.Board(detected.placement + " w - - 0 1")
    except ValueError:
        return 0, False

    right = sum(
        1
        for square in chess.SQUARES
        if expected.piece_at(square) == actual.piece_at(square)
    )
    return right, placement_of(expected_fen) == detected.placement


def run(positions: list[str], verbose: bool) -> int:
    if cairosvg is None:
        print("cairosvg is not installed; vector scenarios cannot be rendered.")
        return 1

    print(f"{len(positions)} positions per scenario\n")
    print(f"{'scenario':22s} {'per square':>12s} {'target':>8s} "
          f"{'per board':>11s} {'target':>8s}")
    print("-" * 68)

    failed_targets = 0
    for scenario in SCENARIOS:
        tally = Tally()
        for index, fen in enumerate(positions):
            image = degrade(render_vector(fen, scenario.size), scenario, index)
            detected = detect_fen(image)
            right, whole = compare(fen, detected)
            tally.squares_right += right
            tally.squares_total += 64
            tally.boards_right += whole
            tally.boards_total += 1
            if not whole and verbose and len(tally.failures) < 5:
                tally.failures.append(
                    f"    {fen}\n      read {detected.placement or '(nothing)'}"
                    f" via {detected.template_set} at {detected.confidence:.2f}"
                )

        square_ok = "ok " if tally.square_rate >= scenario.target_square else "MISS"
        board_ok = "ok " if tally.board_rate >= scenario.target_board else "MISS"
        failed_targets += (square_ok == "MISS") + (board_ok == "MISS")
        print(
            f"{scenario.name:22s} {tally.square_rate:11.3%} "
            f"{scenario.target_square:7.1%} {square_ok} "
            f"{tally.board_rate:10.2%} {scenario.target_board:7.0%} {board_ok}"
        )
        for line in tally.failures:
            print(line)

    # A printed diagram is rarely a bare board. Measured on whole diagrams
    # only: a crop that is out by part of a square still gets most squares
    # right, so a per-square figure would report the failure as a good score.
    print()
    print(f"{'printed as':22s} {'per board':>23s} {'target':>8s}")
    print("-" * 68)
    printed = [(render_vector, *found) for found in DECORATIONS]
    printed += [(render_hatched, *found) for found in HATCHINGS]
    for render, label, options in printed:
        right = 0
        for fen in positions:
            detected = detect_fen(render(fen, 460, **options))
            right += placement_of(fen) == detected.placement
        rate = right / len(positions)
        ok = "ok " if rate >= DECORATION_TARGET else "MISS"
        failed_targets += ok == "MISS"
        print(f"{label:22s} {rate:23.2%} {DECORATION_TARGET:8.0%} {ok}")

    # Font-rendered diagrams are the other half of the printed world.
    print()
    for profile_id in ("chessalpha", "chessmerida", "chess-cases", "chess-leipzig"):
        tally = Tally()
        for fen in positions:
            image = render_with_font(fen, 400, profile_id)
            if image is None:
                break
            right, whole = compare(fen, detect_fen(image))
            tally.squares_right += right
            tally.squares_total += 64
            tally.boards_right += whole
            tally.boards_total += 1
        if tally.boards_total:
            print(
                f"{'font: ' + profile_id:22s} {tally.square_rate:11.3%} "
                f"{'':7s}     {tally.board_rate:10.2%}"
            )

    return 1 if failed_targets else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--positions", type=int, default=25)
    parser.add_argument("--verbose", action="store_true")
    args = parser.parse_args()
    return run(sample_positions(args.positions), args.verbose)


if __name__ == "__main__":
    raise SystemExit(main())
