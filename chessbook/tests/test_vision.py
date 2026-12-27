"""Tests for the diagram recogniser.

The corpus is rendered rather than collected, so the labels are exact and the
whole thing regenerates in seconds. That also measures the case that matters
most in practice: reworking a book whose diagrams this project or a chess font
produced.
"""

from __future__ import annotations

import io
import json

import chess
import numpy as np
import pytest
from chessbook.tools.vision_benchmark import render_hatched
from PIL import Image, ImageFilter

from sigil_chess import bridge
from sigil_chess.core.fen import STARTING_FEN, placement_of
from sigil_chess.render.svg import RenderOptions, render_svg
from sigil_chess.vision import (
    EXTERNAL_SERVICES,
    LocalRecognizer,
    available_recognizers,
    available_sets,
    detect_fen,
    detect_orientation,
    find_board,
    get_recognizer,
    load_sets,
    locate_board,
    orientation_from_pieces,
    scan_images,
    side_to_move_from_caption,
)

try:
    import cairosvg

    HAS_CAIRO = True
except ImportError:  # pragma: no cover - environment dependent
    HAS_CAIRO = False

needs_cairo = pytest.mark.skipif(not HAS_CAIRO, reason="cairosvg is not installed")

MIDGAME = "r1bq1rk1/pp2ppbp/3p1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R w KQ - 0 9"
ITALIAN = "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2N2N2/PPPP1PPP/R1BQK2R w KQkq - 0 1"
ENDGAME = "8/8/8/4k3/8/8/4P3/4K3 w - - 0 1"
EMPTY = "8/8/8/8/8/8/8/8 w - - 0 1"


def render(fen: str, size: int = 400, orientation: str = "white") -> Image.Image:
    svg = render_svg(
        fen,
        RenderOptions(border="none", side_to_move="none", orientation=orientation),
    ).svg
    png = cairosvg.svg2png(
        bytestring=svg.encode("utf-8"),
        output_width=size,
        output_height=size,
        background_color="white",
    )
    return Image.open(io.BytesIO(png)).convert("L")


def squares_right(expected_fen: str, detection) -> int:
    expected = chess.Board(expected_fen)
    actual = chess.Board(detection.placement + " w - - 0 1")
    return sum(
        1 for sq in chess.SQUARES if expected.piece_at(sq) == actual.piece_at(sq)
    )


# --------------------------------------------------------------------------
# Templates
# --------------------------------------------------------------------------


def test_template_sets_are_generated():
    sets = load_sets()
    assert len(sets) >= 3
    assert all(t.is_complete for t in sets)


def test_every_template_cell_is_normalised():
    for template in load_sets()[:4]:
        for cell in template.cells.values():
            assert cell.shape == (48, 48)
            norm = float(np.linalg.norm(cell))
            assert norm == pytest.approx(1.0, abs=1e-6) or norm == 0.0


def test_the_vector_piece_set_is_always_available():
    # It needs no installed font, so it works on any machine.
    assert any(s.startswith("vector-") for s in available_sets())


# --------------------------------------------------------------------------
# Board detection
# --------------------------------------------------------------------------


@needs_cairo
def test_a_plain_board_is_found_whole():
    grey = np.asarray(render(STARTING_FEN), dtype=float)
    board, note = find_board(grey)
    assert board is not None
    # Trimming a board that has no frame shifts the grid by part of a square
    # and ruins every reading, so an untrimmed board must come back untouched.
    assert board.shape == grey.shape
    assert note == ""


@needs_cairo
def test_a_board_on_a_page_is_cropped_out():
    diagram = render(MIDGAME, 300)
    page = Image.new("L", (600, 500), 255)
    page.paste(diagram, (150, 100))
    board, _ = find_board(np.asarray(page, dtype=float))
    assert board is not None
    assert 280 <= board.shape[0] <= 320


def test_a_blank_image_yields_nothing():
    board, note = find_board(np.full((200, 200), 255.0))
    assert board is None
    assert note


def test_a_tiny_image_is_refused():
    board, note = find_board(np.zeros((10, 10)))
    assert board is None
    assert "too small" in note


# --------------------------------------------------------------------------
# Reading positions
# --------------------------------------------------------------------------


@needs_cairo
@pytest.mark.parametrize("fen", [STARTING_FEN, MIDGAME, ENDGAME, EMPTY])
def test_a_clean_diagram_is_read_exactly(fen):
    result = detect_fen(render(fen))
    assert result.ok
    assert result.placement == placement_of(fen)


@needs_cairo
def test_a_pdf_sized_diagram_is_read_exactly():
    assert detect_fen(render(MIDGAME, 260)).placement == placement_of(MIDGAME)


@needs_cairo
def test_a_flipped_diagram_is_read_when_told():
    result = detect_fen(render(MIDGAME, orientation="black"), orientation="black")
    assert result.placement == placement_of(MIDGAME)


@needs_cairo
def test_white_pieces_on_light_squares_are_not_dropped():
    # An outline piece on a pale square is barely louder than an empty one, and
    # a naive occupancy split throws the whole back rank away as "R1B1K1N1".
    result = detect_fen(render(STARTING_FEN))
    assert result.placement.endswith("RNBQKBNR")
    assert "PPPPPPPP" in result.placement


@needs_cairo
def test_a_scanned_diagram_survives_blur_and_noise():
    rng = np.random.default_rng(3)
    blurred = render(MIDGAME, 220).filter(ImageFilter.GaussianBlur(0.6))
    array = np.asarray(blurred, dtype=float) + rng.normal(0, 6, (220, 220))
    noisy = Image.fromarray(np.clip(array, 0, 255).astype("uint8"))

    result = detect_fen(noisy)
    assert result.ok
    # SPEC 6.6 sets 99% per square for a 300 dpi scan.
    assert squares_right(MIDGAME, result) >= 63


@needs_cairo
def test_the_source_style_is_identified():
    assert detect_fen(render(MIDGAME)).template_set.startswith("vector-")


# --------------------------------------------------------------------------
# What a picture cannot tell you
# --------------------------------------------------------------------------


@needs_cairo
def test_the_fields_that_were_not_in_the_picture_are_marked_inferred():
    result = detect_fen(render(MIDGAME))
    assert set(result.inferred_fields) == {
        "side_to_move", "castling", "en_passant", "halfmove", "fullmove",
        # This diagram carries no coordinates, so which way round it is was
        # worked out from the pieces and is a guess like the rest of them.
        "orientation",
    }


@needs_cairo
def test_castling_rights_are_guessed_from_where_the_pieces_stand():
    assert detect_fen(render(STARTING_FEN)).castling == "KQkq"
    assert detect_fen(render(ENDGAME)).castling == "-"


@needs_cairo
def test_the_assembled_fen_is_complete_and_parseable():
    chess.Board(detect_fen(render(MIDGAME)).fen)


@needs_cairo
def test_a_reading_reports_every_square():
    result = detect_fen(render(MIDGAME))
    assert len(result.squares) == 64
    assert {s.square for s in result.squares} == set(chess.SQUARE_NAMES)


@needs_cairo
def test_a_reading_serializes_for_the_interface():
    payload = detect_fen(render(MIDGAME)).to_dict()
    assert payload["ok"] is True
    assert len(payload["squares"]) == 64
    assert payload["inferred_fields"]


# --------------------------------------------------------------------------
# Failure
# --------------------------------------------------------------------------


def test_an_unreadable_image_comes_back_as_data_not_an_exception():
    result = detect_fen("/no/such/file.png")
    assert not result.ok
    assert result.warnings


def test_a_picture_with_no_board_does_not_claim_a_confident_reading():
    noise = Image.fromarray(
        np.random.default_rng(1).integers(0, 255, (200, 200), dtype=np.uint8)
    )
    result = detect_fen(noise)
    assert not result.ok or result.confidence < 0.75


# --------------------------------------------------------------------------
# Recognisers
# --------------------------------------------------------------------------


def test_the_local_recogniser_is_the_default_and_works_offline():
    recogniser = get_recognizer()
    assert isinstance(recogniser, LocalRecognizer)
    assert recogniser.needs_network is False
    assert "local" in available_recognizers()


def test_an_unknown_recogniser_is_refused():
    with pytest.raises(ValueError, match="unknown recogniser"):
        get_recognizer("crystal-ball")


def test_external_services_are_described_not_called():
    assert EXTERNAL_SERVICES
    for service in EXTERNAL_SERVICES:
        payload = service.to_dict()
        assert payload["url"].startswith("https://")
        # The interface has to be able to warn before anything leaves the machine.
        assert payload["sends_image_off_this_machine"] is True
        # Nothing is wired for automated calls without a published API.
        assert payload["has_documented_api"] is False


def test_the_http_seam_refuses_rather_than_guessing():
    from sigil_chess.vision.backends import HttpRecognizer

    with pytest.raises(NotImplementedError, match="No external chess OCR"):
        HttpRecognizer(endpoint="https://example.invalid").read(None)


# --------------------------------------------------------------------------
# Diagrams that are not cropped to the board
# --------------------------------------------------------------------------
#
# Everything above renders with no border, no coordinates and no marker, which
# is the easiest input this recogniser will ever see and is not what a book
# looks like. A crop search alone scored zero on every one of these: the board
# is found near enough to look right and is out by a fraction of a square,
# which accumulates across eight files until the reading is scrambled.


def decorated(fen: str, size: int = 460, **options) -> Image.Image:
    settings = {"side_to_move": "none", "border": "none"}
    settings.update(options)
    svg = render_svg(fen, RenderOptions(**settings)).svg
    png = cairosvg.svg2png(
        bytestring=svg.encode("utf-8"),
        output_width=size,
        background_color="white",
    )
    return Image.open(io.BytesIO(png)).convert("L")


@needs_cairo
@pytest.mark.parametrize(
    "options",
    [
        {"border": "thin"},
        {"border": "double"},
        {"coordinates": True},
        {"coordinates": True, "border": "thin"},
        {"side_to_move": "marker"},
    ],
    ids=["thin-border", "double-border", "coordinates", "both", "marker"],
)
def test_a_decorated_diagram_is_still_read_exactly(options):
    detection = detect_fen(decorated(MIDGAME, **options))
    assert detection.placement == placement_of(MIDGAME)


HATCHED = [
    ({}, 360),
    ({"is_framed": False, "coordinates": False}, 300),
    ({"orientation": "black"}, 420),
    ({"slope": (1.0, -1.0), "lines": 5.0}, 480),
    ({"slope": (2.0, 1.0), "lines": 6.0}, 400),
    ({"is_continuous": True, "lines": 6.3}, 440),
]


@needs_cairo
@pytest.mark.parametrize(("options", "size"), HATCHED)
@pytest.mark.parametrize("fen", [STARTING_FEN, MIDGAME, ENDGAME])
def test_a_board_with_hatched_squares_is_read_exactly(fen, options, size):
    detection = detect_fen(render_hatched(fen, size, **options))
    assert detection.placement == placement_of(fen)
    assert detection.orientation == options.get("orientation", "white")


@needs_cairo
def test_hatching_leaves_nothing_to_review_on_empty_squares():
    board = chess.Board(MIDGAME)
    uncertain = detect_fen(render_hatched(MIDGAME, 480)).uncertain_squares
    assert all(board.piece_at(chess.parse_square(name)) for name in uncertain)


@needs_cairo
@pytest.mark.parametrize("options", [{}, {"coordinates": True}, {"border": "thin"}])
@pytest.mark.parametrize("size", [312, 480, 488, 504])
def test_a_pawn_in_thin_lines_is_not_lost_between_two_pixels(size, options):
    # A crop is only good to a pixel, and the pawn on g2 used to vanish for it.
    assert detect_fen(decorated(ITALIAN, size, **options)).placement == placement_of(ITALIAN)


@needs_cairo
def test_the_crop_the_reading_came_from_is_reported():
    # A wrong crop is obvious on sight and inexplicable from the position
    # alone, so the review dialog has to be able to show it.
    detection = detect_fen(decorated(MIDGAME, border="thin"))
    assert detection.board_box is not None
    top, left, height, width = detection.board_box
    assert 0 <= top < 20 and 0 <= left < 20
    assert abs(height - width) <= 2


@needs_cairo
def test_the_board_is_located_within_a_larger_page():
    # A diagram sitting in white space, which is what a scanned book page looks
    # like once the text around it has been cropped away.
    board = decorated(MIDGAME, size=300, border="thin")
    page = Image.new("L", (520, 480), 255)
    page.paste(board, (140, 90))

    box, _ = locate_board(np.asarray(page, dtype=float))
    assert box is not None
    assert 130 <= box.left <= 150
    assert 80 <= box.top <= 100
    assert detect_fen(page).placement == placement_of(MIDGAME)


# --------------------------------------------------------------------------
# Which way round the board is
# --------------------------------------------------------------------------


@needs_cairo
@pytest.mark.parametrize("facing", ["white", "black"])
def test_orientation_is_read_off_the_coordinates(facing):
    detection = detect_fen(
        decorated(MIDGAME, coordinates=True, orientation=facing)
    )
    assert detection.orientation == facing
    assert detection.orientation_source == "coordinates"
    assert detection.placement == placement_of(MIDGAME)


@needs_cairo
@pytest.mark.parametrize("facing", ["white", "black"])
def test_without_coordinates_the_orientation_is_guessed_and_says_so(facing):
    detection = detect_fen(decorated(MIDGAME, orientation=facing))
    assert detection.orientation == facing
    # Right, but a guess -- and section 6.3 is about never letting those two
    # look the same.
    assert detection.orientation_source == "pieces"
    assert "orientation" in detection.inferred_fields


@needs_cairo
def test_a_stated_orientation_is_not_second_guessed():
    detection = detect_fen(decorated(MIDGAME), orientation="white")
    assert detection.orientation_source == "given"
    assert "orientation" not in detection.inferred_fields


def test_the_piece_heuristic_refuses_when_only_one_side_is_on_the_board():
    grid = [[None] * 8 for _ in range(8)]
    grid[7][4] = "K"
    grid[6][4] = "P"
    reading = orientation_from_pieces(grid)
    # Nothing to compare against, so it does not pretend to have decided.
    assert reading.source == "default"
    assert reading.confidence == 0.0
    assert reading.warnings


def test_orientation_survives_an_image_it_cannot_read():
    from sigil_chess.vision import BoardBox

    reading = detect_orientation(np.zeros((0, 0)), BoardBox(0, 0, 10, 10))
    assert reading.value in ("white", "black")
    assert reading.is_inferred


# --------------------------------------------------------------------------
# Side to move, which is never in the picture
# --------------------------------------------------------------------------


@pytest.mark.parametrize(
    "caption,expected",
    [
        ("White to move", "w"),
        ("Black to play.", "b"),
        ("Diagram 14. White to play and win", "w"),
        ("Pretas jogam e vencem", "b"),
        ("As brancas jogam", "w"),
        ("Las negras juegan", "b"),
        ("Les noirs jouent et gagnent", "b"),
        ("Weiss am Zug", "w"),
        ("Schwarz zieht", "b"),
        ("Il nero muove", "b"),
        ("Zwart aan zet", "b"),
    ],
)
def test_side_to_move_is_read_from_the_caption(caption, expected):
    found = side_to_move_from_caption(caption)
    assert found is not None
    assert found.value == expected
    # The words it was read from travel with it, so the interface can show
    # them rather than asking the reader to take its word for it.
    assert found.evidence


@pytest.mark.parametrize(
    "caption",
    [
        "",
        "Position after 24...Rxf2",
        "1-0",
        "Diagram 7",
        # Says who won, which is not who is to move.
        "White wins the game after a long endgame",
    ],
)
def test_a_caption_that_does_not_say_returns_nothing(caption):
    # Not "w". Handing back a default would hide that a decision was made.
    assert side_to_move_from_caption(caption) is None


@needs_cairo
def test_a_caption_settles_side_to_move_and_is_recorded_as_read():
    detection = detect_fen(decorated(MIDGAME), caption="Black to play")
    assert detection.side_to_move == "b"
    assert detection.side_to_move_source == "caption"
    assert "side_to_move" not in detection.inferred_fields


@needs_cairo
def test_without_a_caption_side_to_move_is_marked_inferred():
    detection = detect_fen(decorated(MIDGAME))
    assert detection.side_to_move == "w"
    assert detection.side_to_move_source == "default"
    assert "side_to_move" in detection.inferred_fields


# --------------------------------------------------------------------------
# Reading a whole book
# --------------------------------------------------------------------------


@needs_cairo
def test_a_batch_lists_the_least_certain_first(tmp_path):
    written = []
    for name, fen, blur in [
        ("clean.png", MIDGAME, 0.0),
        ("smudged.png", ENDGAME, 3.2),
        ("also_clean.png", STARTING_FEN, 0.0),
    ]:
        image = decorated(fen)
        if blur:
            image = image.filter(ImageFilter.GaussianBlur(blur))
        path = tmp_path / name
        image.save(path)
        written.append({
            "bookpath": "OEBPS/Images/" + name,
            "path": str(path),
            "bytes": path.stat().st_size,
        })

    result = scan_images(written)
    ranks = [entry.review_rank for entry in result.entries]
    assert ranks == sorted(ranks)
    assert len(result.entries) == 3


@needs_cairo
def test_a_batch_carries_the_caption_through(tmp_path):
    path = tmp_path / "dg.png"
    decorated(MIDGAME).save(path)
    result = scan_images([{
        "bookpath": "OEBPS/Images/dg.png",
        "path": str(path),
        "caption": "Black to move",
        "bytes": path.stat().st_size,
    }])
    assert result.entries[0].side_to_move == "b"
    assert result.entries[0].side_to_move_source == "caption"


def test_a_batch_skips_what_is_not_a_raster_image(tmp_path):
    result = scan_images([
        {"bookpath": "OEBPS/Images/dg.svg", "path": str(tmp_path / "dg.svg")},
        {"bookpath": "OEBPS/Text/ch1.xhtml", "path": str(tmp_path / "ch1.xhtml")},
    ])
    assert result.entries == []
    assert len(result.skipped) == 2


@needs_cairo
def test_a_batch_can_be_stopped_part_way(tmp_path):
    paths = []
    for index in range(4):
        path = tmp_path / f"dg{index}.png"
        decorated(MIDGAME).save(path)
        paths.append({
            "bookpath": f"OEBPS/Images/dg{index}.png",
            "path": str(path),
        })

    def watch(done, total, bookpath):
        return done < 2

    result = scan_images(paths, progress=watch)
    assert result.cancelled is True
    assert len(result.entries) == 2


@needs_cairo
def test_a_batch_serialises_its_ranking_for_the_interface(tmp_path):
    path = tmp_path / "dg.png"
    decorated(MIDGAME).save(path)
    payload = scan_images([
        {"bookpath": "OEBPS/Images/dg.png", "path": str(path), "bytes": 100}
    ]).to_dict()

    entry = payload["entries"][0]
    # The interface sorts by this rather than reimplementing the rule.
    assert "review_rank" in entry
    assert entry["needs_review"] in (True, False)
    assert payload["counts"]["looked_at"] == 1


def test_a_batch_over_nothing_is_not_an_error():
    result = scan_images([])
    assert result.to_dict()["counts"]["looked_at"] == 0
    assert result.cancelled is False


# --------------------------------------------------------------------------
# Through the bridge
# --------------------------------------------------------------------------


def _read_through_bridge(path, **request) -> dict:
    reply = bridge.read_diagram_json(json.dumps({"path": str(path), **request}))
    return json.loads(reply)["detection"]


@needs_cairo
def test_transparent_light_squares_are_read_as_white_paper(tmp_path):
    opaque = render(ENDGAME).convert("L")
    # Ink stays, white becomes transparent black -- how many web diagrams ship.
    clear = Image.new("RGBA", opaque.size, (0, 0, 0, 0))
    clear.paste(opaque.convert("RGBA"), mask=opaque.point(lambda v: 0 if v > 250 else 255))
    path = tmp_path / "clear.png"
    clear.save(path)

    expected = ENDGAME.split()[0]
    assert _read_through_bridge(path)["placement"] == expected
    assert detect_fen(clear).placement == expected
    region = {"left": 0, "top": 0, "width": clear.width, "height": clear.height}
    assert _read_through_bridge(path, region=region)["placement"] == expected


@needs_cairo
def test_the_board_box_of_a_region_reading_is_in_image_coordinates(tmp_path):
    page = Image.new("L", (900, 700), 255)
    page.paste(render(ENDGAME).convert("L"), (350, 200))
    path = tmp_path / "page.png"
    page.save(path)

    whole = _read_through_bridge(path)["board_box"]
    cropped = _read_through_bridge(
        path, region={"left": 300, "top": 150, "width": 500, "height": 500}
    )["board_box"]

    for key in ("top", "left", "height", "width"):
        assert abs(cropped[key] - whole[key]) <= 3, key
