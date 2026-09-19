"""Tests for sigil_chess.render.

Structure and geometry are checked against the XML. Where a claim is really
about pixels — square colours, orientation — the SVG is rasterised and sampled,
which is the only way to catch a renderer that produces valid XML describing the
wrong picture. Those tests skip when cairosvg is not installed, since it is a
development tool and never ships with the application.
"""

from __future__ import annotations

import io
import re
import xml.etree.ElementTree as ET

import chess
import pytest

from sigil_chess.core.fen import STARTING_FEN
from sigil_chess.render import (
    PIECE_KEYS,
    RenderOptions,
    describe_position,
    piece_shapes,
    render_svg,
)

MIDGAME = "r1bq1rk1/pp2ppbp/3p1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R w KQ - 0 9"
ENDGAME = "8/8/8/4k3/8/8/4P3/4K3 w - - 0 1"
EMPTY = "8/8/8/8/8/8/8/8 w - - 0 1"

try:  # pragma: no cover - environment dependent
    import cairosvg as _cairosvg
    from PIL import Image

    HAS_RASTER = True
except ImportError:  # pragma: no cover
    HAS_RASTER = False

needs_raster = pytest.mark.skipif(not HAS_RASTER, reason="cairosvg is not installed")


def rasterise(svg: str, size: int = 360):
    png = _cairosvg.svg2png(
        bytestring=svg.encode("utf-8"),
        output_width=size,
        output_height=size,
        background_color="white",
    )
    return Image.open(io.BytesIO(png)).convert("RGB")


# --------------------------------------------------------------------------
# Well-formedness and structure
# --------------------------------------------------------------------------


def test_output_is_well_formed_xml():
    root = ET.fromstring(render_svg(STARTING_FEN).svg)
    assert root.tag.endswith("svg")


@pytest.mark.parametrize("fen", [STARTING_FEN, MIDGAME, ENDGAME, EMPTY])
def test_every_position_produces_parseable_svg(fen):
    ET.fromstring(render_svg(fen).svg)


def test_svg_is_self_contained():
    svg = render_svg(MIDGAME, RenderOptions(arrows=["Ge2e4"])).svg
    assert "<script" not in svg
    assert "<image" not in svg
    assert "http://" not in svg.replace("http://www.w3.org", "")
    assert "@import" not in svg


def test_declares_a_viewbox_and_physical_size():
    root = ET.fromstring(render_svg(STARTING_FEN).svg)
    # 360 board + 2x2 border + 15 for the side-to-move marker.
    assert root.get("viewBox") == "0 0 379 364"
    assert root.get("width").endswith("mm")
    assert root.get("height").endswith("mm")


def test_physical_width_follows_the_option():
    result = render_svg(STARTING_FEN, RenderOptions(size_mm=60))
    assert result.width_mm == 60
    assert 'width="60mm"' in result.svg


def test_aspect_ratio_is_preserved_in_millimetres():
    result = render_svg(STARTING_FEN, RenderOptions(size_mm=45))
    root = ET.fromstring(result.svg)
    vb = [float(v) for v in root.get("viewBox").split()]
    assert result.height_mm == pytest.approx(45 * vb[3] / vb[2], abs=0.01)


# --------------------------------------------------------------------------
# Pieces
# --------------------------------------------------------------------------


def test_each_piece_kind_is_defined_once_and_reused():
    svg = render_svg(STARTING_FEN).svg
    # Twelve distinct piece kinds on the board, thirty-two placements.
    assert len(re.findall(r'<g id="[wb][kqrbnp]"', svg)) == 12
    assert len(re.findall(r"<use ", svg)) == 32


def test_only_the_pieces_present_are_defined():
    svg = render_svg(ENDGAME).svg
    ids = set(re.findall(r'<g id="([wb][kqrbnp])"', svg))
    assert ids == {"wk", "wp", "bk"}


def test_piece_definitions_are_emitted_in_a_stable_order():
    first = re.findall(r'<g id="([wb][kqrbnp])"', render_svg(STARTING_FEN).svg)
    second = re.findall(r'<g id="([wb][kqrbnp])"', render_svg(STARTING_FEN).svg)
    assert first == second == sorted(first, key=lambda i: (i[1], i[0] != "w"))


def test_use_carries_both_href_forms_for_older_readers():
    svg = render_svg(ENDGAME).svg
    assert 'xmlns:xlink="http://www.w3.org/1999/xlink"' in svg
    assert 'href="#wk"' in svg
    assert 'xlink:href="#wk"' in svg


def test_compat_can_be_switched_off():
    svg = render_svg(ENDGAME, RenderOptions(compat_xlink=False)).svg
    assert "xlink" not in svg
    assert 'href="#wk"' in svg


def test_all_six_piece_shapes_exist():
    for key in PIECE_KEYS:
        assert piece_shapes(key)


def test_unknown_piece_is_rejected():
    with pytest.raises(KeyError):
        piece_shapes("X")


def test_pieces_stay_inside_their_square():
    for key in PIECE_KEYS:
        for shape in piece_shapes(key):
            if shape.kind == "polygon":
                points = shape.data
            else:
                cx, cy, rx, ry = shape.data
                points = ((cx - rx, cy - ry), (cx + rx, cy + ry))
            for x, y in points:
                assert 0 <= x <= 45, f"{key} overflows horizontally at {x}"
                assert 0 <= y <= 45, f"{key} overflows vertically at {y}"


# --------------------------------------------------------------------------
# Geometry
# --------------------------------------------------------------------------


@needs_raster
def test_a1_is_dark_and_h1_is_light():
    img = rasterise(
        render_svg(EMPTY, RenderOptions(border="none", side_to_move="none")).svg
    )

    def sample(name: str):
        file = ord(name[0]) - 97
        rank = int(name[1]) - 1
        return img.getpixel((file * 45 + 22, (7 - rank) * 45 + 22))

    light, dark = (240, 217, 181), (181, 136, 99)
    assert sample("a1")[0] == pytest.approx(dark[0], abs=12)
    assert sample("h1")[0] == pytest.approx(light[0], abs=12)
    assert sample("a8")[0] == pytest.approx(light[0], abs=12)
    assert sample("h8")[0] == pytest.approx(dark[0], abs=12)


@needs_raster
def test_square_colours_are_unchanged_by_flipping():
    plain = rasterise(
        render_svg(EMPTY, RenderOptions(border="none", side_to_move="none")).svg
    )
    flipped = rasterise(
        render_svg(
            EMPTY,
            RenderOptions(border="none", side_to_move="none", orientation="black"),
        ).svg
    )
    # The chequer pattern is symmetric under a half turn, so flipping the board
    # must not move a single square's colour.
    assert plain.tobytes() == flipped.tobytes()


def piece_position(svg: str, piece_id: str) -> tuple[float, float]:
    match = re.search(
        rf'<use [^>]*href="#{piece_id}"[^>]*x="([\d.]+)" y="([\d.]+)"', svg
    )
    assert match, f"{piece_id} was not placed"
    return float(match.group(1)), float(match.group(2))


def test_orientation_moves_the_pieces():
    white_view = render_svg(ENDGAME).svg
    black_view = render_svg(ENDGAME, RenderOptions(orientation="black")).svg
    assert white_view != black_view

    # The white king on e1 is at the bottom seen from White, the top from Black.
    _, y_white = piece_position(white_view, "wk")
    _, y_black = piece_position(black_view, "wk")
    assert y_white > y_black
    assert y_white == pytest.approx(2 + 7 * 45)  # border + seven squares down
    assert y_black == pytest.approx(2)


def test_coordinates_are_drawn_when_asked():
    svg = render_svg(ENDGAME, RenderOptions(coordinates=True)).svg
    for label in "abcdefgh":
        assert f">{label}</text>" in svg
    for label in "12345678":
        assert f">{label}</text>" in svg


def test_coordinates_are_absent_by_default():
    assert "<text" not in render_svg(ENDGAME).svg


def file_labels_left_to_right(svg: str) -> list[str]:
    """The file letters in the order a reader sees them, not document order."""
    found = re.findall(
        r'<text x="([\d.]+)"[^>]*text-anchor="middle"[^>]*>([a-h])</text>', svg
    )
    return [label for _, label in sorted(found, key=lambda item: float(item[0]))]


def test_coordinates_follow_orientation():
    normal = render_svg(ENDGAME, RenderOptions(coordinates=True)).svg
    flipped = render_svg(
        ENDGAME, RenderOptions(coordinates=True, orientation="black")
    ).svg
    assert file_labels_left_to_right(normal) == list("abcdefgh")
    assert file_labels_left_to_right(flipped) == list("hgfedcba")


# --------------------------------------------------------------------------
# Borders, markers, marks
# --------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("style", "expected"), [("none", 0), ("thin", 1), ("double", 2)]
)
def test_border_styles(style, expected):
    svg = render_svg(EMPTY, RenderOptions(border=style, side_to_move="none")).svg
    assert len(re.findall(r'<rect[^>]*fill="none"', svg)) == expected


def test_side_to_move_marker_is_hollow_for_white_and_filled_for_black():
    white = render_svg("4k3/8/8/8/8/8/8/4K3 w - - 0 1").svg
    black = render_svg("4k3/8/8/8/8/8/8/4K3 b - - 0 1").svg
    assert 'width="8" height="8" fill="none"' in white
    assert 'width="8" height="8" fill="#111111"' in black


def test_side_to_move_marker_can_be_suppressed():
    svg = render_svg(ENDGAME, RenderOptions(side_to_move="none")).svg
    assert 'width="8" height="8"' not in svg


def test_highlights_are_drawn():
    svg = render_svg(ENDGAME, RenderOptions(highlights=["Rd5", "e4"])).svg
    assert svg.count("opacity=") >= 2
    assert "#c33c3c" in svg  # the R colour
    assert "#d6a319" in svg  # the default for a bare square


def test_last_move_is_highlighted_on_both_squares():
    plain = render_svg(ENDGAME).svg
    marked = render_svg(ENDGAME, RenderOptions(last_move="e2e4")).svg
    assert marked.count("opacity=") == plain.count("opacity=") + 2


def test_arrows_are_drawn_with_a_head():
    svg = render_svg(ENDGAME, RenderOptions(arrows=["Ge2e4"])).svg
    assert "<marker" in svg
    assert "marker-end=" in svg
    assert "#3f9c35" in svg


def test_malformed_marks_are_ignored_rather_than_crashing():
    svg = render_svg(
        ENDGAME, RenderOptions(arrows=["nonsense", "Gz9z9"], highlights=["zz"])
    ).svg
    ET.fromstring(svg)
    assert "<marker" not in svg


# --------------------------------------------------------------------------
# Accessibility
# --------------------------------------------------------------------------


def test_title_and_description_are_present():
    svg = render_svg(ENDGAME).svg
    assert "<title>Chess diagram, White to move</title>" in svg
    assert "<desc>" in svg


def test_caption_replaces_the_generated_title():
    svg = render_svg(ENDGAME, RenderOptions(caption="Position after 24...Kd7")).svg
    assert "<title>Position after 24...Kd7</title>" in svg


def test_description_lists_the_pieces_the_way_a_book_would():
    text = describe_position(chess.Board(ENDGAME))
    assert text == "White: Ke1; e2. Black: Ke5."


def test_description_of_the_starting_position():
    text = describe_position(chess.Board())
    assert text.startswith("White: Ke1; Qd1; Ra1, Rh1; Bc1, Bf1; Nb1, Ng1;")
    assert "Black: Ke8;" in text


def test_description_of_an_empty_board():
    assert describe_position(chess.Board(None)) == "White: no pieces. Black: no pieces."


def test_alt_text_is_usable_for_an_img_tag():
    result = render_svg(ENDGAME)
    assert result.alt_text.startswith("Chess diagram, White to move.")
    assert "Ke1" in result.alt_text


def test_special_characters_in_a_caption_are_escaped():
    svg = render_svg(ENDGAME, RenderOptions(caption='A & B <c> "d"')).svg
    assert "&amp;" in svg and "&lt;" in svg and "&quot;" in svg
    ET.fromstring(svg)


# --------------------------------------------------------------------------
# Determinism, caching and budgets
# --------------------------------------------------------------------------


def test_rendering_is_byte_deterministic():
    assert render_svg(STARTING_FEN).svg == render_svg(STARTING_FEN).svg
    assert render_svg(MIDGAME).svg == render_svg(MIDGAME).svg


def test_cache_key_is_stable_for_the_same_input():
    assert render_svg(MIDGAME).cache_key == render_svg(MIDGAME).cache_key


def test_cache_key_changes_with_the_position():
    assert render_svg(MIDGAME).cache_key != render_svg(ENDGAME).cache_key


def test_cache_key_changes_with_the_options():
    a = render_svg(MIDGAME).cache_key
    b = render_svg(MIDGAME, RenderOptions(orientation="black")).cache_key
    c = render_svg(MIDGAME, RenderOptions(size_mm=60)).cache_key
    assert len({a, b, c}) == 3


def test_equivalent_fens_share_a_cache_key():
    # A placement-only FEN normalises to the same position, so it must not
    # produce a second copy of the same diagram in the book.
    full = render_svg("8/8/8/4k3/8/8/4P3/4K3 w - - 0 1").cache_key
    partial = render_svg("8/8/8/4k3/8/8/4P3/4K3").cache_key
    assert full == partial


def test_typical_diagram_stays_well_under_budget():
    # SPEC 5.7: the median book diagram is the number that matters.
    assert render_svg(ENDGAME).byte_size < 3000
    assert render_svg(MIDGAME).byte_size < 6500


def test_worst_case_diagram_is_bounded():
    # Thirty-two pieces plus coordinates plus a double border.
    worst = render_svg(
        STARTING_FEN, RenderOptions(coordinates=True, border="double")
    )
    assert worst.byte_size < 8500


# --------------------------------------------------------------------------
# Input handling
# --------------------------------------------------------------------------


def test_placement_only_fen_renders():
    result = render_svg("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR")
    assert result.fen == STARTING_FEN
    ET.fromstring(result.svg)


def test_illegal_but_readable_position_still_renders():
    # An editor has to show you the position you are halfway through fixing.
    result = render_svg("4k3/8/8/8/8/8/8/4K3 w K - 0 1")
    ET.fromstring(result.svg)


def test_unreadable_fen_raises():
    with pytest.raises(ValueError, match="8 ranks"):
        render_svg("garbage")


def test_empty_board_renders_without_pieces():
    svg = render_svg(EMPTY).svg
    assert "<use " not in svg
    assert "<defs>" not in svg
    ET.fromstring(svg)


def test_result_serializes_for_the_bridge():
    payload = render_svg(ENDGAME).to_dict()
    assert payload["fen"].startswith("8/8/8/4k3")
    assert payload["byte_size"] == len(payload["svg"].encode("utf-8"))
    assert payload["cache_key"]
