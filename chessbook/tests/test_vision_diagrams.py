"""Reading diagrams that are kept as pictures.

The other vision tests draw their diagrams with cairo and are skipped where it
is missing, which is most of the build machines. These are ready drawn, so that
every platform reads a board. The labels are in DejaVu Serif, the face Linux
draws them in.
"""

from __future__ import annotations

from pathlib import Path

import chess
import numpy as np
import pytest
from PIL import Image

from sigil_chess.core.fen import placement_of
from sigil_chess.vision import detect_fen, find_board, load_sets, scan_images
from sigil_chess.vision.detect import on_white_paper
from sigil_chess.vision.templates import CELL, TemplateSet, fit_cell, trim_cell

DIAGRAMS = Path(__file__).parent / "corpus" / "diagrams"
MIDGAME = "r1bq1rk1/pp2ppbp/3p1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R w KQ - 0 9"


def path_of(facing: str) -> str:
    return str(DIAGRAMS / f"midgame_{facing}.png")


@pytest.mark.parametrize("facing", ["white", "black"])
def test_the_position_and_the_side_at_the_bottom_are_read(facing):
    detection = detect_fen(path_of(facing))
    assert detection.placement == placement_of(MIDGAME)
    assert detection.orientation == facing
    assert detection.orientation_source == "coordinates"
    assert chess.Board(detection.fen).is_valid()


@pytest.mark.parametrize("facing", ["white", "black"])
def test_a_hatched_board_in_a_double_frame_is_read(facing):
    detection = detect_fen(str(DIAGRAMS / f"hatched_{facing}.png"))
    assert detection.placement == placement_of(MIDGAME)
    assert detection.orientation == facing
    assert detection.orientation_source == "coordinates"
    board = chess.Board(MIDGAME)
    assert all(board.piece_at(chess.parse_square(name)) for name in detection.uncertain_squares)


def test_a_reading_serialises_for_the_interface():
    payload = detect_fen(path_of("white")).to_dict()
    assert payload["ok"]
    assert len(payload["squares"]) == 64
    assert payload["board_box"]["height"] == payload["board_box"]["width"]


def test_the_board_is_cropped_out_of_its_margins():
    with Image.open(path_of("white")) as picture:
        grey = np.asarray(picture, dtype=float)
    board, _ = find_board(grey)
    assert board is not None
    assert board.shape[0] == board.shape[1] < grey.shape[0]


def test_a_picture_without_transparency_is_already_on_paper():
    with Image.open(path_of("white")) as picture:
        assert on_white_paper(picture).tobytes() == picture.convert("L").tobytes()


def test_a_transparent_page_shows_the_paper():
    picture = Image.new("RGBA", (8, 8), (0, 0, 0, 0))
    assert set(on_white_paper(picture).tobytes()) == {255}


def test_a_template_set_of_the_callers_own_is_used():
    vector = next(found for found in load_sets() if found.source == "vector")
    own = TemplateSet("mine", "Mine", "vector")
    for (piece, is_light), cell in vector.cells.items():
        own.add(piece, is_light, cell)
    assert own.is_complete
    assert own.cell("K", True) == pytest.approx(vector.cell("K", True))
    detection = detect_fen(path_of("white"), template_sets=(own,))
    assert detection.template_set == "mine"
    assert detection.placement == placement_of(MIDGAME)


def test_a_cell_is_trimmed_and_brought_to_size():
    cell = np.full((50, 50), 200.0)
    assert trim_cell(cell).shape < cell.shape
    assert fit_cell(cell).shape == (CELL, CELL)


def test_a_batch_reports_each_picture_and_stops_when_told():
    images = [{"path": path_of(facing), "bookpath": f"{facing}.png"} for facing in ("white", "black")]
    seen = []

    def progress(index, total, bookpath):
        seen.append((index, total, bookpath))
        return index < 1

    result = scan_images(images, progress=progress)
    assert seen == [(0, 2, "white.png"), (1, 2, "black.png")]
    assert result.cancelled
    (entry,) = result.entries
    assert entry.ok
    assert entry.review_rank == entry.confidence
    assert entry.to_dict()["placement"] == placement_of(MIDGAME)
