"""Phase 7 — what a book gives a reader who cannot see the diagrams.

A chess book is the hard case for accessibility: its argument is carried by
pictures, and a reader using a screen reader gets nothing from a picture of a
board. Everything here is about the two halves of solving that — putting the
position into words on every diagram, and *saying so in the package metadata*
so that a catalogue, a library, or a reading system's accessibility filter can
find the book at all.

The second half is the one that is easy to fake. The metadata is a claim, and
these tests are mostly about the claim being derived from what the build
actually shipped rather than asserted because it is usually true.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import re
import xml.etree.ElementTree as ET
from pathlib import Path

import pytest

from sigil_chess.core.pgn import read_pgn_file
from sigil_chess.layout import BookOptions, EpubBuilder, build_book

CORPUS = Path(__file__).parent / "corpus" / "pgn"

OPF_NS = {"opf": "http://www.idpf.org/2007/opf"}


def opf_of(files: dict[str, bytes]) -> ET.Element:
    return ET.fromstring(files["OEBPS/content.opf"].decode("utf-8"))


def metas(root: ET.Element, prop: str) -> list[str]:
    return [
        (element.text or "")
        for element in root.iter("{http://www.idpf.org/2007/opf}meta")
        if element.get("property") == prop
    ]


@pytest.fixture(scope="module")
def games():
    return read_pgn_file(CORPUS / "01_simple.pgn").games


# --------------------------------------------------------------------------
# The metadata a reading system's accessibility filter reads
# --------------------------------------------------------------------------


def test_a_built_book_declares_its_access_modes(games):
    result = build_book(games, BookOptions(auto_diagram_every=4))
    root = opf_of(result.files)
    assert set(metas(root, "schema:accessMode")) == {"textual", "visual"}
    assert metas(root, "schema:accessibilityHazard") == ["none"]


def test_a_fully_described_book_claims_textual_is_enough(games):
    """The claim that matters: this book can be read without seeing it."""
    result = build_book(games, BookOptions(auto_diagram_every=4))
    root = opf_of(result.files)
    assert result.diagram_count > 0
    assert "textual" in metas(root, "schema:accessModeSufficient")


def test_a_book_with_an_undescribed_diagram_does_not_claim_it():
    """The test the whole design is for.

    Metadata that says "textual is sufficient" is a promise to a reader who
    cannot see. A build that made that promise from a constant would keep
    making it after a renderer stopped writing alt text, and the reader would
    find out on the page where it mattered.
    """
    builder = EpubBuilder(title="Half described")
    builder.add(
        "Text/one.xhtml",
        '<?xml version="1.0" encoding="utf-8"?>'
        '<html xmlns="http://www.w3.org/1999/xhtml"><body>'
        '<figure class="cb-diagram"><img src="a.svg" alt="White: Ke1. Black: Ke8."/></figure>'
        '<figure class="cb-diagram"><img src="b.svg" alt=""/></figure>'
        "</body></html>",
        in_spine=True,
    )
    files = builder.build()

    assert (builder.diagram_count, builder.described_diagram_count) == (2, 1)
    root = opf_of(files)
    sufficient = metas(root, "schema:accessModeSufficient")
    assert "textual" not in sufficient
    assert "textual,visual" in sufficient
    assert "1 of 2" in metas(root, "schema:accessibilitySummary")[0]


def test_the_side_to_move_marker_does_not_count_as_describing_a_diagram():
    """The caption carries an aria-label of its own, and it means something else.

    Every diagram the composer emits ends with
    ``<span class="cb-stm-marker" aria-label="White to move">``. Searching the
    whole figure for an aria-label therefore found one every time, so the audit
    answered "described" without ever looking at the board — and
    ``accessModeSufficient: textual`` became a constant rather than a measured
    claim. Knowing which side moves is not a description of the position.
    """
    builder = EpubBuilder(title="Marker only")
    builder.add(
        "Text/one.xhtml",
        '<?xml version="1.0" encoding="utf-8"?>'
        '<html xmlns="http://www.w3.org/1999/xhtml"><body>'
        '<figure class="cb-diagram" data-stm="w"><img src="a.svg" alt=""/>'
        '<figcaption class="cb-diagram-caption">'
        '<span class="cb-stm-marker" aria-label="White to move"></span>'
        "</figcaption></figure>"
        "</body></html>",
        in_spine=True,
    )
    files = builder.build()

    assert (builder.diagram_count, builder.described_diagram_count) == (1, 0)
    assert "textual" not in metas(opf_of(files), "schema:accessModeSufficient")


def test_a_described_board_still_counts_with_a_caption_present():
    builder = EpubBuilder(title="Described")
    builder.add(
        "Text/one.xhtml",
        '<?xml version="1.0" encoding="utf-8"?>'
        '<html xmlns="http://www.w3.org/1999/xhtml"><body>'
        '<figure class="cb-diagram" data-stm="w">'
        '<img src="a.svg" alt="White: Ke1. Black: Ke8."/>'
        '<figcaption class="cb-diagram-caption">'
        '<span class="cb-stm-marker" aria-label="White to move"></span>'
        "</figcaption></figure>"
        "</body></html>",
        in_spine=True,
    )
    files = builder.build()

    assert (builder.diagram_count, builder.described_diagram_count) == (1, 1)
    assert "textual" in metas(opf_of(files), "schema:accessModeSufficient")


def test_a_book_with_no_diagrams_is_textual_throughout():
    builder = EpubBuilder(title="Prose only")
    builder.add(
        "Text/one.xhtml",
        '<?xml version="1.0" encoding="utf-8"?>'
        '<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Words.</p></body></html>',
        in_spine=True,
    )
    root = opf_of(builder.build())
    assert "textual" in metas(root, "schema:accessModeSufficient")
    assert metas(root, "schema:accessibilityFeature") == [
        "tableOfContents", "readingOrder", "structuralNavigation",
    ]


def test_the_font_mode_board_counts_as_described(games):
    """The chess-font board *is* text, so its description is an aria-label.

    A diagram whose glyphs read out as ``CDDDDDDDDE`` is worse than one with no
    text at all, and the label is what stops that. Counting only ``alt`` would
    have declared every font-mode book unreadable without sight, which is the
    opposite of true.
    """
    result = build_book(games, BookOptions(diagram_mode="font", auto_diagram_every=4))
    root = opf_of(result.files)
    assert result.diagram_count > 0
    assert "textual" in metas(root, "schema:accessModeSufficient")

    document = next(
        value.decode("utf-8") for name, value in result.files.items()
        if name.endswith(".xhtml") and "cb-font-board" in value.decode("utf-8")
    )
    assert 'role="img"' in document
    assert 'aria-label="' in document


def test_the_described_features_are_only_claimed_when_earned(games):
    result = build_book(games, BookOptions(auto_diagram_every=4))
    features = metas(opf_of(result.files), "schema:accessibilityFeature")
    assert "alternativeText" in features
    assert "longDescription" in features
    assert "structuralNavigation" in features


# --------------------------------------------------------------------------
# The summary a catalogue shows a human
# --------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("language", "needle"),
    [("en", "written out piece by piece"),
     ("pt", "peça a peça"),
     ("es", "pieza por pieza"),
     ("de", "Figur für Figur"),
     ("fr", "pièce par pièce")],
)
def test_the_summary_is_in_the_book_language(games, language, needle):
    """A summary in a language the reader does not read does not do its job."""
    result = build_book(
        games, BookOptions(auto_diagram_every=4, language=language)
    )
    summary = metas(opf_of(result.files), "schema:accessibilitySummary")[0]
    assert needle in summary


def test_an_unknown_language_falls_back_to_english(games):
    result = build_book(games, BookOptions(auto_diagram_every=4, language="is"))
    summary = metas(opf_of(result.files), "schema:accessibilitySummary")[0]
    assert "written out piece by piece" in summary


def test_the_summary_counts_the_diagrams_the_book_has(games):
    result = build_book(games, BookOptions(auto_diagram_every=4))
    summary = metas(opf_of(result.files), "schema:accessibilitySummary")[0]
    assert f"All {result.diagram_count} chess diagrams" in summary


# --------------------------------------------------------------------------
# The descriptions themselves
# --------------------------------------------------------------------------


def test_every_diagram_in_a_built_book_carries_the_position_in_words(games):
    """Not a label -- the position, piece by piece. It is the only access."""
    result = build_book(games, BookOptions(auto_diagram_every=4))
    found = 0
    for name, payload in result.files.items():
        if not name.endswith(".xhtml"):
            continue
        text = payload.decode("utf-8")
        for figure in re.finditer(r"<figure[^>]*cb-diagram.*?</figure>", text, re.S):
            found += 1
            alt = re.search(r'alt="([^"]*)"', figure.group())
            assert alt is not None, figure.group()[:200]
            assert "White:" in alt.group(1)
            assert "Black:" in alt.group(1)
    assert found == result.diagram_count


def test_the_svg_itself_is_labelled_for_a_reader_that_reaches_it(games):
    """An <img> hides the SVG's own labels, and a direct link does not."""
    result = build_book(games, BookOptions(auto_diagram_every=4))
    svg = next(
        payload.decode("utf-8") for name, payload in result.files.items()
        if name.endswith(".svg")
    )
    assert 'role="img"' in svg
    assert "<title>" in svg
    assert "<desc>" in svg
    assert "White:" in svg


def test_the_audit_reads_the_markup_and_not_a_counter():
    """A renderer that stopped writing alt text cannot fool the audit."""
    builder = EpubBuilder(title="Claimed")
    builder.diagram_count = 99
    builder.described_diagram_count = 99
    builder.add(
        "Text/one.xhtml",
        '<html xmlns="http://www.w3.org/1999/xhtml"><body>'
        '<figure class="cb-diagram"><img src="a.svg"/></figure></body></html>',
        in_spine=True,
    )
    builder.build()
    assert (builder.diagram_count, builder.described_diagram_count) == (1, 0)


# --------------------------------------------------------------------------
# The set-up position, which belongs to no move
# --------------------------------------------------------------------------


def setup_game():
    """A one-move game that starts from a position, the way a study does."""
    import chess

    from sigil_chess.core.game import Game, Move

    fen = "8/8/4k3/8/8/4K3/4P3/8 w - - 0 1"
    board = chess.Board(fen)
    move = board.parse_san("Ke4")
    board.push(move)
    return Game(
        headers={"White": "?", "Black": "?", "Result": "*"},
        start_fen=fen,
        result="*",
        moves=[Move(san="Ke4", uci=move.uci(), fen_after=board.fen(), ply=1)],
    )


def test_an_exercise_shows_the_position_it_asks_about():
    """The whole content of an exercise book, and it belonged to no move.

    Diagrams attach to moves, so the position a study *starts* from could not
    be drawn at all. An endgame sample book came out with zero diagrams, which
    is how this was found.
    """
    from sigil_chess.layout.book import BookSpec, build

    result = build([setup_game()], BookSpec(template="puzzle-book", indexes=[]))
    assert result.diagram_count == 1

    document = next(
        payload.decode("utf-8") for name, payload in result.files.items()
        if name.endswith(".xhtml") and b"cb-diagram" in payload
    )
    # The position asked about, not the one after the answer's first move.
    assert 'data-fen="8/8/4k3/8/8/4K3/4P3/8 w - - 0 1"' in document


def test_a_design_that_does_not_want_it_does_not_get_it():
    """A collection of games played from the start has nothing to gain."""
    from sigil_chess.layout.book import BookSpec, build

    result = build([setup_game()], BookSpec(template="nic-classic", indexes=[]))
    assert result.diagram_count == 0


def test_the_starting_diagram_is_described_like_any_other():
    """It goes through the same renderer, so it carries the same alt text."""
    from sigil_chess.layout.book import BookSpec, build

    result = build([setup_game()], BookSpec(template="puzzle-book", indexes=[]))
    root = opf_of(result.files)
    assert "textual" in metas(root, "schema:accessModeSufficient")
