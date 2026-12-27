#!/usr/bin/env python3
"""Work out how a chess font encodes a board, by looking at it.

Diagram fonts map ordinary characters to board squares, and every family does it
differently. Shipping a character map copied from memory or from a forum post is
how a book comes out as gibberish, so this derives the map from the font file
itself and reports how sure it is.

    python chessbook/tools/derive_font_profile.py "ChessMerida.ttf"
    python chessbook/tools/derive_font_profile.py --all --write

How it works
------------
Borders and empty squares are found structurally. A glyph whose ink lies in a
single edge of the cell is that edge's border; one whose ink sits in a single
corner is that corner; a glyph that fills its cell evenly is the dark square;
one that renders nothing is the light square. This part needs no reference and
is reliable.

Pieces are checked against the convention rather than against a reference font.
Cross-font glyph correlation was tried first and does not work: an outline white
piece and a filled black one share almost no ink, so a rook fails to match a
rook across families. What does work is testing the properties the Marroquin
encoding guarantees, none of which need a second font:

* all twenty-four characters render something;
* every upper-case character is darker than its lower-case twin, because the
  upper case adds the dark square's shading;
* black pieces carry more ink than white ones, being filled rather than drawn;
* the twelve light-square glyphs are mutually distinct.

A font that passes all four follows the convention. One that does not is tried
with the map of Chess Alpha, which was read off its glyphs by eye and has to pass
the same four tests. ChessBase's Fritz fails with both and needs its own map.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
PROFILE_DIR = ROOT / "src" / "Resource_Files" / "python3lib" / "sigil_chess" / "render" / "profiles"

FONT_DIRS = [
    Path(os.path.expandvars(r"%LOCALAPPDATA%\Microsoft\Windows\Fonts")),
    Path(os.path.expandvars(r"%WINDIR%\Fonts")),
    Path("/usr/share/fonts"),
    Path("/Library/Fonts"),
    Path.home() / ".fonts",
]

PIECES = ("K", "Q", "R", "B", "N", "P")

#: The Marroquin convention, confirmed against Chess Merida: lower case is a
#: light square, upper case the same piece on a dark square; white pieces use
#: their English letters, black pieces a second alphabet.
MARROQUIN = {
    "light": {"P": "p", "N": "n", "B": "b", "R": "r", "Q": "q", "K": "k",
              "p": "o", "n": "m", "b": "v", "r": "t", "q": "w", "k": "l"},
    "dark": {"P": "P", "N": "N", "B": "B", "R": "R", "Q": "Q", "K": "K",
             "p": "O", "n": "M", "b": "V", "r": "T", "q": "W", "k": "L"},
}

#: Chess Alpha keeps white knights at H, and gives N to the black bishop.
ALPHA = {
    "light": {"P": "p", "N": "h", "B": "b", "R": "r", "Q": "q", "K": "k",
              "p": "o", "n": "j", "b": "n", "r": "t", "q": "w", "k": "l"},
    "dark": {"P": "P", "N": "H", "B": "B", "R": "R", "Q": "Q", "K": "K",
             "p": "O", "n": "J", "b": "N", "r": "T", "q": "W", "k": "L"},
}

RENDER_SIZE = 72
MATCH_SIZE = 48


@dataclass
class Derivation:
    """What was found in one font, and how confident the finding is."""

    path: str
    family: str
    symbol_encoded: bool
    empty_light: str = ""
    empty_dark: str = ""
    #: {style name: {frame role: character}}. Chess fonts usually carry two or
    #: three frame weights, and a book wants to choose.
    borders: dict[str, dict[str, str]] = field(default_factory=dict)
    candidates: dict[str, list[tuple[str, float]]] = field(default_factory=dict)
    squares: dict[str, dict[str, str]] = field(default_factory=dict)
    scores: dict[str, float] = field(default_factory=dict)
    notes: list[str] = field(default_factory=list)

    @property
    def confidence(self) -> float:
        return min(self.scores.values()) if self.scores else 0.0

    @property
    def conforms(self) -> bool:
        """True when the font can be shipped with one of the known maps.

        Everything must hold: a font that shades only some of its dark squares
        would produce a board with holes in it, which is worse than refusing.
        """
        return (
            bool(self.empty_light)
            and bool(self.empty_dark)
            and bool(self.borders)
            and self.confidence >= 0.999
        )


# --------------------------------------------------------------------------
# Rendering
# --------------------------------------------------------------------------


def load_font(path: Path, size: int) -> tuple[ImageFont.FreeTypeFont, bool]:
    """Load a font, coping with the symbol cmap older chess fonts use.

    Fonts like Chess Merida map their glyphs at U+F020 rather than U+0020.
    FreeType exposes that through the "symb" encoding; plain loading silently
    renders nothing at all, which is a very confusing way to fail.
    """
    try:
        font = ImageFont.truetype(str(path), size, encoding="symb")
        if _renders_anything(font):
            return font, True
    except OSError:
        pass
    return ImageFont.truetype(str(path), size), False


def _renders_anything(font: ImageFont.FreeTypeFont) -> bool:
    probe = "".join(chr(c) for c in range(0x41, 0x5B))
    image = Image.new("L", (font.size * 4, font.size * 2), 255)
    ImageDraw.Draw(image).text((0, 0), probe, font=font, fill=0)
    return bool((255 - np.asarray(image, float)).sum())


def cell_size(font: ImageFont.FreeTypeFont) -> tuple[int, int]:
    ascent, descent = font.getmetrics()
    return max(1, round(font.getlength("p"))), ascent + descent


def render_cell(font: ImageFont.FreeTypeFont, char: str) -> np.ndarray:
    width, height = cell_size(font)
    image = Image.new("L", (width, height), 255)
    ImageDraw.Draw(image).text((0, 0), char, font=font, fill=0)
    return 255 - np.asarray(image, dtype=float)


# --------------------------------------------------------------------------
# Structural detection
# --------------------------------------------------------------------------


def ink_grid(cell: np.ndarray) -> np.ndarray:
    height, width = cell.shape
    hs, ws = height // 3, width // 3
    return np.array(
        [[cell[r * hs:(r + 1) * hs, c * ws:(c + 1) * ws].mean() for c in range(3)]
         for r in range(3)]
    )


def structural_role(cell: np.ndarray) -> str | None:
    """Name a glyph that is part of the frame, or the empty dark square.

    A border cell's ink hugs the side that touches the board, so the glyph for
    the row *above* the board carries a line along its *bottom*. Names here are
    the position in the frame, not the position of the ink.
    """
    density = cell.mean()
    if density == 0:
        return "empty_light"

    grid = ink_grid(cell)
    faint = 5.0
    top, bottom = grid[0].mean(), grid[2].mean()
    left, right = grid[:, 0].mean(), grid[:, 2].mean()
    centre = grid[1, 1]

    if centre < faint:
        if top > faint and bottom < faint and left > faint and right > faint:
            return "bottom"  # ink along the top edge -> the row below the board
        if bottom > faint and top < faint and left > faint and right > faint:
            return "top"
        if left > faint and right < faint and top > faint and bottom > faint:
            return "right"
        if right > faint and left < faint and top > faint and bottom > faint:
            return "left"

        quadrants = {
            "bottom_right": grid[0, 0],
            "bottom_left": grid[0, 2],
            "top_right": grid[2, 0],
            "top_left": grid[2, 2],
        }
        lit = [name for name, value in quadrants.items() if value > faint]
        if len(lit) == 1 and density < 10:
            return lit[0]

    # An evenly filled cell with no distinct shape is the shaded dark square.
    if density > 25 and grid.min() > 20 and (grid.max() - grid.min()) < 12:
        return "empty_dark"
    return None


# --------------------------------------------------------------------------
# Piece matching
# --------------------------------------------------------------------------


def cosine(a: np.ndarray, b: np.ndarray) -> float:
    denominator = np.linalg.norm(a) * np.linalg.norm(b)
    return float((a * b).sum() / denominator) if denominator else 0.0


def check_convention(
    cells: dict[str, np.ndarray], squares: dict[str, dict[str, str]]
) -> tuple[dict[str, float], list[str]]:
    """Score how well a font follows an encoding.

    Each score is the fraction of cases that behaved as the convention requires.
    A conforming font scores 1.0 on all four.
    """
    light_chars = [squares["light"][k] for k in squares["light"]]
    dark_chars = [squares["dark"][k] for k in squares["dark"]]
    white_light = [squares["light"][k] for k in ("P", "N", "B", "R", "Q", "K")]
    black_light = [squares["light"][k] for k in ("p", "n", "b", "r", "q", "k")]

    present = [c for c in light_chars + dark_chars if cells.get(c) is not None]
    rendered = sum(1 for c in present if cells[c].sum() > 0)

    shaded = sum(
        1
        for light, dark in zip(light_chars, dark_chars, strict=True)
        if cells.get(dark) is not None
        and cells.get(light) is not None
        and cells[dark].mean() > cells[light].mean() + 3
    )
    filled = sum(
        1
        for white, black in zip(white_light, black_light, strict=True)
        if cells.get(black) is not None
        and cells.get(white) is not None
        and cells[black].mean() > cells[white].mean() + 3
    )

    pairs, distinct = 0, 0
    for i, first in enumerate(light_chars):
        for second in light_chars[i + 1:]:
            if cells.get(first) is None or cells.get(second) is None:
                continue
            pairs += 1
            distinct += cosine(cells[first], cells[second]) < 0.95

    scores = {
        "renders": rendered / max(1, len(light_chars) + len(dark_chars)),
        "dark_is_shaded": shaded / max(1, len(light_chars)),
        "black_is_filled": filled / max(1, len(white_light)),
        "glyphs_distinct": distinct / max(1, pairs),
    }
    notes = [
        f"{name} scored {value:.2f}"
        for name, value in scores.items()
        if value < 0.999
    ]
    return {k: round(v, 3) for k, v in scores.items()}, notes


FRAME_ROLES = (
    "top_left", "top", "top_right",
    "left", "right",
    "bottom_left", "bottom", "bottom_right",
)

STYLE_NAMES = ("thick", "thin", "hairline", "extra")


def row_profile(cell: np.ndarray, columns: slice) -> np.ndarray:
    band = cell[:, columns]
    profile = band.mean(axis=1)
    norm = np.linalg.norm(profile)
    return profile / norm if norm else profile


def column_profile(cell: np.ndarray, rows: slice) -> np.ndarray:
    band = cell[rows, :]
    profile = band.mean(axis=0)
    norm = np.linalg.norm(profile)
    return profile / norm if norm else profile


def joins_horizontally(left: np.ndarray, right: np.ndarray) -> float:
    """How well two glyphs' ink lines up across a shared vertical seam.

    Ranking frame characters by ink weight is not enough: a font carries
    several weights and the ranks do not line up between corners and edges, so
    a thin edge ends up paired with a medium corner and the frame has a step in
    it. Whether two characters actually meet is decidable — compare the ink at
    the edges that touch.
    """
    width = left.shape[1]
    band = max(2, width // 8)
    return float((row_profile(left, slice(width - band, width))
                  * row_profile(right, slice(0, band))).sum())


def joins_vertically(top: np.ndarray, bottom: np.ndarray) -> float:
    height = top.shape[0]
    band = max(2, height // 8)
    return float((column_profile(top, slice(height - band, height))
                  * column_profile(bottom, slice(0, band))).sum())


def _seam_score(corner: np.ndarray, joins: tuple) -> float:
    """How well a corner meets each of the two edges it sits between.

    ``h-after`` means the edge follows the corner horizontally, so the corner's
    right side must line up with the edge's left; ``h-before`` is the mirror.
    """
    total = 0.0
    for edge, direction in joins:
        if direction == "h-after":
            total += joins_horizontally(corner, edge)
        elif direction == "h-before":
            total += joins_horizontally(edge, corner)
        elif direction == "v-after":
            total += joins_vertically(corner, edge)
        else:
            total += joins_vertically(edge, corner)
    return total


def group_border_styles(
    candidates: dict[str, list[tuple[str, float]]],
    cells: dict[str, np.ndarray],
) -> dict[str, dict[str, str]]:
    """Sort frame characters into sets whose members actually meet.

    Edges are ranked by ink weight and each rank becomes one style. Corners are
    then chosen per style by seam continuity: the top-left corner is whichever
    candidate joins that style's top edge cleanly.
    """
    ranked = {
        role: [char for char, _ in sorted(found, key=lambda item: -item[1])]
        for role, found in candidates.items()
    }
    edges = ("top", "bottom", "left", "right")
    depth = min((len(ranked.get(role, [])) for role in edges), default=0)

    styles: dict[str, dict[str, str]] = {}
    for index in range(min(depth, len(STYLE_NAMES))):
        style = {role: ranked[role][index] for role in edges}
        top, bottom = cells[style["top"]], cells[style["bottom"]]
        left, right = cells[style["left"]], cells[style["right"]]

        # Each corner must meet the two edges it sits between: the top-left
        # corner joins the top edge on its right and the left edge below it.
        seams = {
            "top_left": ((top, "h-after"), (left, "v-after")),
            "top_right": ((top, "h-before"), (right, "v-after")),
            "bottom_left": ((bottom, "h-after"), (left, "v-before")),
            "bottom_right": ((bottom, "h-before"), (right, "v-before")),
        }

        complete = True
        for role, joins in seams.items():
            options = ranked.get(role, [])
            if not options:
                complete = False
                break
            style[role] = max(
                options, key=lambda char, joins=joins: _seam_score(cells[char], joins)
            )
        if complete:
            styles[STYLE_NAMES[index]] = style
    return styles


def derive(path: Path) -> Derivation:
    font, symbol = load_font(path, RENDER_SIZE)
    from fontTools.ttLib import TTFont

    try:
        with TTFont(str(path), fontNumber=0, lazy=True, ignoreDecompileErrors=True) as tt:
            family = tt["name"].getDebugName(1) or path.stem
    except Exception:
        family = path.stem

    result = Derivation(path=str(path), family=family, symbol_encoded=symbol)
    cells = {chr(code): render_cell(font, chr(code)) for code in range(0x20, 0x7F)}

    # Frame and empty squares, from shape alone.
    for char, cell in cells.items():
        role = structural_role(cell)
        if role == "empty_light" and not result.empty_light:
            result.empty_light = char
        elif role == "empty_dark" and not result.empty_dark:
            result.empty_dark = char
        elif role and role not in ("empty_light", "empty_dark"):
            result.candidates.setdefault(role, []).append((char, cell.mean()))

    result.borders = group_border_styles(result.candidates, cells)
    for squares in (MARROQUIN, ALPHA):
        scores, notes = check_convention(cells, squares)
        # The convention's own scores are the ones to report when neither fits.
        if not result.scores or min(scores.values()) >= 0.999:
            result.squares = {k: dict(v) for k, v in squares.items()}
            result.scores, result.notes = scores, notes
        if result.confidence >= 0.999:
            break
    return result


# --------------------------------------------------------------------------
# Profiles
# --------------------------------------------------------------------------


def to_profile(result: Derivation, identifier: str) -> dict:
    return {
        "id": identifier,
        "display_name": result.family,
        "family": result.family,
        "source_file": Path(result.path).name,
        "symbol_encoded": result.symbol_encoded,
        "license": "unverified - confirm before redistributing",
        "bundled": False,
        "squares": {
            "light": {"empty": result.empty_light, **result.squares.get("light", {})},
            "dark": {"empty": result.empty_dark, **result.squares.get("dark", {})},
        },
        "border": result.borders,
        "metrics": {"line_height": 1.0, "letter_spacing": 0},
        "derivation": {
            "confidence": round(result.confidence, 3),
            "scores": result.scores,
            "notes": result.notes,
        },
    }


def find_fonts(names: list[str]) -> list[Path]:
    found = []
    for name in names:
        candidate = Path(name)
        if candidate.is_file():
            found.append(candidate)
            continue
        for directory in FONT_DIRS:
            path = directory / name
            if path.is_file():
                found.append(path)
                break
        else:
            print(f"  not found: {name}", file=sys.stderr)
    return found


def all_chess_fonts() -> list[Path]:
    found = []
    for directory in FONT_DIRS:
        if not directory.is_dir():
            continue
        for path in sorted(directory.glob("*")):
            if path.suffix.lower() in (".ttf", ".otf") and _looks_like_chess(path.name):
                found.append(path)
    return found


def _looks_like_chess(name: str) -> bool:
    lowered = name.lower()
    return any(
        word in lowered
        for word in ("chess", "fritz", "figurine", "merida", "alpha", "cases")
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fonts", nargs="*", help="font file names or paths")
    parser.add_argument("--all", action="store_true", help="every chess font found")
    parser.add_argument("--write", action="store_true", help="save profiles to disk")
    args = parser.parse_args()

    paths = all_chess_fonts() if args.all else find_fonts(args.fonts)
    if not paths:
        print("No fonts to inspect.", file=sys.stderr)
        return 1

    conforming = 0
    for path in paths:
        identifier = path.stem.lower().replace(" ", "-")
        try:
            result = derive(path)
        except Exception as exc:
            print(f"{path.name:34s} FAILED: {exc}")
            continue

        flag = "ok " if result.conforms else "-- "
        conforming += result.conforms
        print(
            f"{flag}{path.name:32s} light={result.empty_light!r:4s} "
            f"dark={result.empty_dark!r:4s} molduras={list(result.borders)}"
        )
        for note in result.notes:
            print(f"     {note}")

        if args.write and result.conforms:
            PROFILE_DIR.mkdir(parents=True, exist_ok=True)
            target = PROFILE_DIR / f"{identifier}.json"
            target.write_text(
                json.dumps(to_profile(result, identifier), indent=2, ensure_ascii=False)
                + "\n",
                encoding="utf-8",
            )
            print(f"     wrote {target.relative_to(ROOT)}")

    print(f"\n{conforming} of {len(paths)} font(s) follow a known map.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
