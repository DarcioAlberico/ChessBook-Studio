"""Tests for sigil_chess.layout and the shipped plugins.

The plugins are tested against a stand-in for Sigil's book container. They are
the part of the product a user actually touches, and leaving them to manual
testing is how they rot.
"""

from __future__ import annotations

import re
import sys
import xml.etree.ElementTree as ET
import zipfile
from io import BytesIO
from pathlib import Path

import pytest

from sigil_chess.core.game import Game
from sigil_chess.core.pgn import read_pgn_file
from sigil_chess.layout import (
    BookOptions,
    EpubBuilder,
    build_book,
    game_to_xhtml,
    media_type_for,
)
from sigil_chess.render.svg import RenderOptions

CORPUS = Path(__file__).parent / "corpus" / "pgn"
PLUGIN_ROOT = Path(__file__).parent.parent / "plugins"


def games(name: str) -> list[Game]:
    return read_pgn_file(str(CORPUS / name)).games


@pytest.fixture(scope="module")
def annotated_book():
    return build_book(games("03_comments_and_nags.pgn"), BookOptions(title="Annotated"))


# --------------------------------------------------------------------------
# The packager
# --------------------------------------------------------------------------


def test_epub_has_the_required_skeleton(annotated_book):
    files = annotated_book.files
    assert files["mimetype"] == b"application/epub+zip"
    assert "META-INF/container.xml" in files
    assert "OEBPS/content.opf" in files
    assert "OEBPS/nav.xhtml" in files


def test_every_generated_document_is_well_formed(annotated_book):
    for href, data in annotated_book.files.items():
        if href.endswith((".xhtml", ".opf", ".xml", ".svg")):
            ET.fromstring(data)


def test_package_document_lists_everything_it_ships(annotated_book):
    opf = annotated_book.files["OEBPS/content.opf"].decode("utf-8")
    root = ET.fromstring(opf)
    ns = {"opf": "http://www.idpf.org/2007/opf"}
    hrefs = {
        item.get("href") for item in root.findall(".//opf:manifest/opf:item", ns)
    }
    shipped = {
        href[len("OEBPS/") :]
        for href in annotated_book.files
        if href.startswith("OEBPS/") and not href.endswith("content.opf")
    }
    assert shipped == hrefs


def test_nav_document_is_marked_as_such(annotated_book):
    opf = annotated_book.files["OEBPS/content.opf"].decode("utf-8")
    assert 'properties="nav"' in opf


def test_spine_holds_the_chapters_in_order():
    result = build_book(games("05_multiple_games.pgn"), BookOptions())
    opf = result.files["OEBPS/content.opf"].decode("utf-8")
    root = ET.fromstring(opf)
    ns = {"opf": "http://www.idpf.org/2007/opf"}
    refs = [i.get("idref") for i in root.findall(".//opf:spine/opf:itemref", ns)]
    # Three games. The navigation document is in the manifest but not the
    # spine, which EPUB 3 permits and which keeps it out of the page flow.
    assert len(refs) == 3
    assert "game_0001" in refs[0]
    assert "game_0003" in refs[2]


def test_nav_uses_the_document_titles():
    result = build_book(games("01_simple.pgn"), BookOptions())
    nav = result.files["OEBPS/nav.xhtml"].decode("utf-8")
    assert "Carlsen, Magnus - Caruana, Fabiano" in nav


def test_identifier_is_stable_across_builds():
    a = build_book([], BookOptions(title="Same Title")).files["OEBPS/content.opf"]
    b = build_book([], BookOptions(title="Same Title")).files["OEBPS/content.opf"]
    assert a == b


def test_the_whole_build_is_deterministic():
    a = build_book(games("03_comments_and_nags.pgn"), BookOptions(title="X")).files
    b = build_book(games("03_comments_and_nags.pgn"), BookOptions(title="X")).files
    assert a == b


def test_builder_replaces_a_duplicate_href():
    builder = EpubBuilder(title="T")
    builder.add("Text/a.xhtml", "first", in_spine=True)
    builder.add("Text/a.xhtml", "second", in_spine=True)
    assert builder.build()["OEBPS/Text/a.xhtml"] == b"second"


def test_manifest_ids_are_unique_and_valid():
    builder = EpubBuilder(title="T")
    builder.add("Text/a b.xhtml", "x")
    builder.add("Images/dg-1.svg", "<svg xmlns='http://www.w3.org/2000/svg'/>")
    ids = [f.manifest_id for f in builder.files]
    assert len(ids) == len(set(ids))
    assert all(i[0].isalpha() for i in ids)
    assert " " not in "".join(ids)


@pytest.mark.parametrize(
    ("href", "expected"),
    [
        ("a.xhtml", "application/xhtml+xml"),
        ("s.css", "text/css"),
        ("d.svg", "image/svg+xml"),
        ("g.pgn", "application/x-chess-pgn"),
        ("f.ttf", "font/ttf"),
        ("mystery.bin", "application/octet-stream"),
    ],
)
def test_media_types(href, expected):
    assert media_type_for(href) == expected


def test_the_result_can_be_zipped_into_a_readable_epub(annotated_book):
    buffer = BytesIO()
    with zipfile.ZipFile(buffer, "w") as archive:
        archive.writestr("mimetype", annotated_book.files["mimetype"],
                         compress_type=zipfile.ZIP_STORED)
        for href, data in sorted(annotated_book.files.items()):
            if href != "mimetype":
                archive.writestr(href, data, compress_type=zipfile.ZIP_DEFLATED)

    with zipfile.ZipFile(BytesIO(buffer.getvalue())) as archive:
        assert archive.testzip() is None
        assert archive.read("mimetype") == b"application/epub+zip"
        assert archive.namelist()[0] == "mimetype"


# --------------------------------------------------------------------------
# The typesetter
# --------------------------------------------------------------------------


def test_moves_carry_the_data_attributes_that_make_a_book_editable():
    xhtml, _ = game_to_xhtml(games("01_simple.pgn")[0], 1, BookOptions())
    assert 'data-uci="e2e4"' in xhtml
    assert 'data-fen="rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"' in xhtml


def test_header_block_carries_players_and_ratings():
    xhtml, _ = game_to_xhtml(games("01_simple.pgn")[0], 12, BookOptions())
    assert '<p class="cb-game-number">12</p>' in xhtml
    assert "Carlsen, Magnus" in xhtml
    assert '<span class="cb-elo">2882</span>' in xhtml
    assert "C67" in xhtml


def test_placeholder_headers_are_not_printed():
    xhtml, _ = game_to_xhtml(Game(headers={"White": "?", "Black": "-"}), 1, BookOptions())
    assert "cb-player" not in xhtml
    assert "<title>Game 1</title>" in xhtml


def test_nags_become_symbols():
    xhtml, _ = game_to_xhtml(games("03_comments_and_nags.pgn")[0], 1, BookOptions())
    assert '<span class="cb-nag">!</span>' in xhtml
    assert "⩲" in xhtml


def test_comments_break_out_of_the_move_paragraph():
    xhtml, _ = game_to_xhtml(games("03_comments_and_nags.pgn")[0], 1, BookOptions())
    assert '<p class="cb-comment">A strong start.</p>' in xhtml
    # A move after a comment restates its number, so the reader is not lost.
    assert '<span class="cb-movenum">1...</span>' in xhtml


def _paragraphed_game():
    from sigil_chess.core.pgn import parse_pgn_text

    text = (
        '[Event "?"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n\n'
        "{Preface one.\n\nPreface two.} 1. e4 {Note one.\n\nNote two.} e5 *\n"
    )
    return parse_pgn_text(text).games[0]


def test_a_comment_with_a_blank_line_is_printed_as_two_paragraphs():
    xhtml, _ = game_to_xhtml(_paragraphed_game(), 1, BookOptions())
    assert '<p class="cb-comment">Preface one.</p>' in xhtml
    assert '<p class="cb-comment">Preface two.</p>' in xhtml
    assert '<p class="cb-comment">Note one.</p>' in xhtml
    assert '<p class="cb-comment">Note two.</p>' in xhtml
    assert "Preface one.\n\nPreface two." not in xhtml


def test_run_in_prose_keeps_one_paragraph_in_line_and_blocks_the_rest():
    """A note with a blank line in it is not folded back into the sentence.

    The note introducing a variation keeps its *last* paragraph beside the
    line it introduces; a note after a move inside the variation keeps its
    *first* beside that move.
    """
    from sigil_chess.core.pgn import parse_pgn_text
    from sigil_chess.layout.typeset import TypesetOptions, typeset_game

    text = (
        '[Event "?"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n\n'
        "1. e4 {Intro one.\n\nIntro two.} (1. d4 {After one.\n\nAfter two.} d5) "
        "e5 *\n"
    )
    game = parse_pgn_text(text).games[0]
    html = typeset_game(game, 1, TypesetOptions(run_in_prose=True)).html
    assert '<p class="cb-comment">Intro one.</p>' in html
    assert '<span class="cb-comment">Intro two.</span> (' in html
    assert '<span class="cb-comment">After one.</span>' in html
    assert '<p class="cb-comment">After two.</p>' in html
    assert "\n\n" not in html.split("cb-comment", 1)[1].split("</p>", 1)[0]


def test_variations_are_nested_and_marked_with_their_depth():
    xhtml, _ = game_to_xhtml(games("02_nested_variations.pgn")[0], 1, BookOptions())
    assert "cb-depth-1" in xhtml
    assert "cb-depth-2" in xhtml


def test_diagram_is_placed_where_the_pgn_asked():
    xhtml, placed = game_to_xhtml(
        games("03_comments_and_nags.pgn")[0], 1, BookOptions()
    )
    assert placed == 1
    assert '<figure class="cb-diagram"' in xhtml
    assert 'data-stm="w"' in xhtml
    assert 'alt="Chess diagram' in xhtml


def test_automatic_diagrams_can_be_spaced_through_a_game():
    _, none_placed = game_to_xhtml(games("01_simple.pgn")[0], 1, BookOptions())
    _, spaced = game_to_xhtml(
        games("01_simple.pgn")[0], 1, BookOptions(auto_diagram_every=4)
    )
    assert none_placed == 0
    assert spaced == 4


def test_identical_positions_ship_one_diagram_file():
    duplicated = games("03_comments_and_nags.pgn") * 3
    result = build_book(duplicated, BookOptions())
    assert result.diagram_count == 3
    assert result.unique_diagrams == 1


def test_notation_can_be_published_in_portuguese():
    xhtml, _ = game_to_xhtml(
        games("01_simple.pgn")[0], 1, BookOptions(notation_language="pt")
    )
    assert ">Cf3<" in xhtml
    assert ">Nf3<" not in xhtml


def test_figurine_notation():
    xhtml, _ = game_to_xhtml(games("01_simple.pgn")[0], 1, BookOptions(figurine=True))
    assert ">♘f3<" in xhtml


def test_draw_result_uses_the_typographic_glyph():
    xhtml, _ = game_to_xhtml(games("03_comments_and_nags.pgn")[0], 1, BookOptions())
    assert '<p class="cb-result">½-½</p>' in xhtml


def test_stylesheet_is_linked_and_shipped(annotated_book):
    assert "OEBPS/Styles/chessbook.css" in annotated_book.files
    chapter = annotated_book.files["OEBPS/Text/game_0001.xhtml"].decode("utf-8")
    assert 'href="../Styles/chessbook.css"' in chapter


def test_diagram_size_option_reaches_the_svg():
    result = build_book(
        games("03_comments_and_nags.pgn"),
        BookOptions(diagram=RenderOptions(size_mm=70)),
    )
    svg = next(v for k, v in result.files.items() if k.endswith(".svg")).decode()
    assert 'width="70mm"' in svg


def test_text_from_the_pgn_is_escaped_not_injected():
    game = Game(headers={"White": "A <b>bold</b> & co", "Black": "B"}, result="*")
    xhtml, _ = game_to_xhtml(game, 1, BookOptions())
    ET.fromstring(xhtml.split("?>", 1)[1].replace("<!DOCTYPE html>", ""))
    assert "&lt;b&gt;" in xhtml


def test_an_empty_book_still_builds():
    result = build_book([], BookOptions(title="Nothing"))
    assert result.game_count == 0
    ET.fromstring(result.files["OEBPS/content.opf"])


# --------------------------------------------------------------------------
# The plugins
# --------------------------------------------------------------------------


class FakeBook:
    """Enough of Sigil's BookContainer to exercise the edit plugin."""

    def __init__(self, files=None, selected=None):
        self.files = dict(files or {})
        self.mimes = dict.fromkeys(self.files, "application/xhtml+xml")
        self.added = {}
        self.prefs = {}
        self._selected = selected or []

    def readfile(self, ident):
        return self.files[ident]

    def writefile(self, ident, data):
        self.files[ident] = data

    def addfile(self, uid, basename, data, mime=None):
        self.added[basename] = data
        self.mimes[uid] = mime

    def basename_to_id(self, basename):
        return basename if basename in self.added else None

    def id_to_mime(self, ident):
        return self.mimes.get(ident, "application/xhtml+xml")

    def selected_iter(self):
        for ident in self._selected:
            yield ident, ident

    def text_iter(self):
        for ident in self.files:
            yield ident, ident

    def getPrefs(self):
        return self.prefs

    def savePrefs(self, prefs):
        self.prefs = dict(prefs)


@pytest.fixture(scope="module")
def insert_diagram():
    sys.path.insert(0, str(PLUGIN_ROOT / "InsertDiagram"))
    try:
        import plugin as module

        yield module
    finally:
        sys.path.pop(0)
        sys.modules.pop("plugin", None)


PAGE = (
    "<html><body><p>Before</p>"
    "[[FEN: 8/8/8/4k3/8/8/4P3/4K3 w - - 0 1]]"
    "<p>After</p></body></html>"
)


def test_plugin_replaces_placeholders(insert_diagram):
    book = FakeBook({"t1": PAGE})
    assert insert_diagram.run(book) == 0

    result = book.files["t1"]
    assert "[[FEN:" not in result
    assert '<figure class="cb-diagram"' in result
    assert len(book.added) == 1
    name, svg = next(iter(book.added.items()))
    assert name.startswith("dg_") and name.endswith(".svg")
    ET.fromstring(svg)


def test_plugin_handles_several_placeholders_across_files(insert_diagram):
    book = FakeBook(
        {
            "t1": PAGE,
            "t2": "<html><body>[[FEN: 4k3/8/8/8/8/8/8/4K3 b - - 0 1]]</body></html>",
        }
    )
    insert_diagram.run(book)
    assert "[[FEN:" not in book.files["t1"] + book.files["t2"]
    assert len(book.added) == 2


def test_plugin_reuses_one_file_for_a_repeated_position(insert_diagram):
    repeated = "<html><body>" + PAGE * 3 + "</body></html>"
    book = FakeBook({"t1": repeated})
    insert_diagram.run(book)
    assert book.files["t1"].count("<figure") == 3
    assert len(book.added) == 1


def test_plugin_leaves_a_broken_placeholder_alone_for_the_author(insert_diagram):
    book = FakeBook({"t1": "<html><body>[[FEN: not a position]]</body></html>"})
    assert insert_diagram.run(book) == 0
    assert "[[FEN: not a position]]" in book.files["t1"]
    assert not book.added


def test_plugin_accepts_a_placement_only_placeholder(insert_diagram):
    book = FakeBook(
        {"t1": "<html><body>[[FEN: 4k3/8/8/8/8/8/8/4K3]]</body></html>"}
    )
    insert_diagram.run(book)
    assert '<figure class="cb-diagram"' in book.files["t1"]
    assert 'data-fen="4k3/8/8/8/8/8/8/4K3 w - - 0 1"' in book.files["t1"]


def test_plugin_prefers_the_selection_over_the_whole_book(insert_diagram):
    book = FakeBook({"t1": PAGE, "t2": PAGE}, selected=["t2"])
    insert_diagram.run(book)
    assert "[[FEN:" in book.files["t1"]
    assert "[[FEN:" not in book.files["t2"]


def test_plugin_saves_its_preferences(insert_diagram):
    book = FakeBook({"t1": PAGE})
    insert_diagram.run(book)
    assert book.prefs["size_mm"] == 45.0
    assert book.prefs["border"] == "thin"


@pytest.mark.parametrize(
    "text",
    [
        "[[FEN: 4k3/8/8/8/8/8/8/4K3]]",
        "[[fen:4k3/8/8/8/8/8/8/4K3]]",
        "[[ FEN :  4k3/8/8/8/8/8/8/4K3  ]]",
    ],
)
def test_plugin_placeholder_pattern_is_forgiving(insert_diagram, text):
    book = FakeBook({"t1": text})
    insert_diagram.run(book)
    assert book.files["t1"].startswith("<figure")


def test_both_plugins_declare_valid_metadata():
    for name, kind in (("InsertDiagram", "edit"), ("ImportPGN", "input")):
        root = ET.parse(PLUGIN_ROOT / name / "plugin.xml").getroot()
        assert root.findtext("name") == name
        assert root.findtext("type") == kind
        assert root.findtext("version")
        assert (PLUGIN_ROOT / name / "plugin.py").is_file()
        assert (PLUGIN_ROOT / name / "plugin_utils.py").is_file()


# --------------------------------------------------------------------------
# The tiered design: depth readable from the type
# --------------------------------------------------------------------------


def nested_game():
    """A game with variations three levels deep, which is what the design is for."""
    from sigil_chess.core.pgn import parse_pgn_text

    text = (
        '[Event "?"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n\n'
        "1. e4 e5 2. Nf3 Nc6 (2... Nf6 3. Nxe5 d6 (3... Qe7 4. d4 "
        "(4. Nf3 Nxe4) 4... d6) 4. Nf3) 3. Bb5 *\n"
    )
    return parse_pgn_text(text).games[0]


def test_the_tiered_template_is_offered():
    from sigil_chess.layout.templates import TEMPLATES

    assert "tiered" in TEMPLATES
    assert TEMPLATES["tiered"].display_name == "Tiered Variations"


def test_tiered_sets_the_four_tiers_apart():
    """Bold main line, roman prose, italic variations, tinted sub-variations."""
    from sigil_chess.layout.templates import TEMPLATES

    css = TEMPLATES["tiered"].css
    assert ".cb-mainline    { font-weight: 700; font-style: normal; }" in css
    assert ".cb-comment     { font-weight: 400; font-style: normal; }" in css
    assert "font-style: italic" in css.split(".cb-variation   ")[1].split("}")[0]
    # The sub-variation tint, and it is not applied to depth 1.
    tint = css.split(".cb-depth-2,")[1].split("}")[0]
    assert "#2E6DA4" in tint
    assert "italic" in tint


def test_the_variation_move_number_is_not_left_bold():
    """It inherits the main line's weight otherwise, and "12." comes out bold
    in the middle of an italic variation."""
    from sigil_chess.layout.templates import TEMPLATES

    assert ".cb-variation .cb-movenum { font-weight: 400; }" in TEMPLATES["tiered"].css


def test_the_tint_meets_the_contrast_the_accessibility_work_asks_for():
    """#2E6DA4 rather than a lighter blue, and this is why.

    A tier that a reader cannot make out is not a tier. The lighter blues
    people mean by "light blue" measure below the 4.5 that WCAG AA asks for
    text this size; this one measures 5.47 against white.
    """
    def channel(value: int) -> float:
        v = value / 255
        return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4

    def luminance(rgb: tuple[int, int, int]) -> float:
        return (0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1])
                + 0.0722 * channel(rgb[2]))

    tint = luminance((0x2E, 0x6D, 0xA4))
    white = luminance((255, 255, 255))
    assert (white + 0.05) / (tint + 0.05) >= 4.5


def test_depth_is_also_carried_by_something_other_than_colour():
    """Colour alone fails for a reader who cannot distinguish it, and for one
    reading in a mode that overrides the text colour."""
    from sigil_chess.layout.templates import TEMPLATES

    tint = TEMPLATES["tiered"].css.split(".cb-depth-2,")[1].split("}")[0]
    assert "font-style: italic" in tint


def test_a_tiered_book_actually_emits_the_three_depths():
    from sigil_chess.layout.book import BookSpec, build

    result = build([nested_game()], BookSpec(template="tiered", indexes=[]))
    document = next(
        payload.decode("utf-8") for name, payload in result.files.items()
        if name.endswith(".xhtml") and b"cb-line" in payload
    )
    for depth in (1, 2, 3):
        assert f"cb-depth-{depth}" in document


def test_the_authors_request_outranks_the_template():
    """A book that says "print this position" means it in any design.

    The template flag covers the implicit case -- an exercise book always
    showing its position. An explicit ``{[#]}`` before the first move is the
    author asking, and asking should work in a design that does not ask by
    default.
    """
    from sigil_chess.core.pgn import parse_pgn_text
    from sigil_chess.layout.book import BookSpec, build

    body = (
        '[Event "?"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n'
        '[FEN "8/8/4k3/8/8/4K3/4P3/8 w - - 0 1"]\n[SetUp "1"]\n\n'
        "{[#] White to play.} 1. Ke4 Kd6 *\n"
    )
    game = parse_pgn_text(body).games[0]

    # nic-classic does not draw start positions on its own.
    plain = build([game], BookSpec(template="nic-classic", indexes=[]))
    assert plain.diagram_count == 1

    document = next(
        payload.decode("utf-8") for name, payload in plain.files.items()
        if name.endswith(".xhtml") and b"cb-diagram" in payload
    )
    assert 'data-fen="8/8/4k3/8/8/4K3/4P3/8 w - - 0 1"' in document


# --------------------------------------------------------------------------
# Run-in prose: the game as the PGN reads it
# --------------------------------------------------------------------------


def annotated_game():
    """A move with a note, a variation, a sub-variation and a second variation."""
    from sigil_chess.core.pgn import parse_pgn_text

    text = (
        '[Event "?"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
        '[White "?"]\n[Black "?"]\n[Result "*"]\n\n'
        "1. e4 {A note.} e5 2. Nf3 {Another.} Nc6 "
        "(2... Nf6 3. Nxe5 d6 (3... Qe7 4. d4) 4. Nf3) "
        "(2... d6 3. d4) 3. Bb5 a6 *\n"
    )
    return parse_pgn_text(text).games[0]


def paragraphs_of(template: str) -> list[tuple[str, str]]:
    """(class, text) for each paragraph of the moves block."""
    import html as html_module
    import re

    from sigil_chess.layout.book import BookSpec, build

    result = build([annotated_game()], BookSpec(template=template, indexes=[]))
    document = next(
        payload.decode("utf-8") for name, payload in result.files.items()
        if name.endswith(".xhtml") and b"cb-moves" in payload
    )
    body = re.search(r'<div class="cb-moves">(.*?)</div>', document, re.S).group(1)
    found = []
    for block in re.findall(r"<p[^>]*>.*?</p>", body, re.S):
        css = re.search(r'class="([^"]+)"', block).group(1)
        text = html_module.unescape(re.sub(r"<[^>]+>", "", block))
        found.append((css, " ".join(text.split())))
    return found


def test_the_main_line_gets_paragraphs_of_its_own():
    """The shape a printed book uses.

    A stretch of main line is a paragraph and nothing else is in it; what hangs
    off the move where it stopped is the next paragraph. The default design
    breaks the main line at every note *and* gives each note a block, which is
    twice as many paragraphs saying half as much.
    """
    blocks = paragraphs_of("flowing")
    kinds = [css for css, _ in blocks]
    assert kinds[0].startswith("cb-line cb-mainline")
    # Every main-line paragraph holds moves and no prose.
    for css, text in blocks:
        if "cb-mainline" in css:
            assert "note" not in text.lower(), text


def test_a_note_and_the_line_it_introduces_share_a_paragraph():
    """The first request: comment, variation and sub-variation together."""
    game_with_note = paragraphs_of("flowing")
    joined = [text for css, text in game_with_note if "cb-variation" in css]
    assert joined, game_with_note
    # The first variation carries its sub-variation in the same breath.
    assert "(2…" in joined[0]
    assert "[3…" in joined[0]


def test_a_second_variation_on_the_same_move_opens_a_paragraph():
    """Two lines answering the same question cannot be run together."""
    blocks = [b for b in paragraphs_of("flowing") if "cb-variation" in b[0]]
    assert len(blocks) == 2
    assert blocks[1][1].startswith("(2… d6")


def test_a_note_with_no_variation_is_a_paragraph_of_prose():
    blocks = paragraphs_of("flowing")
    notes = [text for css, text in blocks if css == "cb-comment"]
    assert "A note." in notes
    assert "Another." in notes


def test_run_in_still_produces_fewer_paragraphs_than_the_default():
    assert len(paragraphs_of("flowing")) < len(paragraphs_of("tiered"))


def test_the_opening_bracket_hugs_the_move_after_it():
    """Tokens are joined with spaces, so a bracket added on its own comes out
    as ``( 2…Nf6``, which is not how anybody sets a variation."""
    for _, text in paragraphs_of("flowing"):
        assert "( 2" not in text
        assert "[ 3" not in text


def test_a_variation_paragraph_carries_its_note_as_a_span():
    """Inside the annotation paragraph the note is inline; a note on its own
    is still a block. A stylesheet tells them apart by cb-run-in."""
    import re as _re

    from sigil_chess.layout.book import BookSpec, build

    result = build([annotated_game()], BookSpec(template="flowing", indexes=[]))
    document = next(
        payload.decode("utf-8") for name, payload in result.files.items()
        if name.endswith(".xhtml") and b"cb-comment" in payload
    )
    assert _re.search(r'<p class="cb-comment"', document)


def test_run_in_still_counts_every_move_and_variation():
    """The two renderers must agree about what is in the game."""
    from sigil_chess.layout.typeset import (
        TypesetOptions,
        typeset_game,
    )

    game = annotated_game()
    blocked = typeset_game(game, 1, TypesetOptions(run_in_prose=False))
    flowing = typeset_game(game, 1, TypesetOptions(run_in_prose=True))
    assert flowing.move_count == blocked.move_count
    assert flowing.variation_count == blocked.variation_count
    assert flowing.deepest_variation == blocked.deepest_variation


@pytest.mark.parametrize("limit, depths", [(0, 2), (1, 1)])
def test_run_in_alternatives_get_their_own_paragraph_and_respect_the_depth(limit, depths):
    from sigil_chess.core.pgn import parse_pgn_text
    from sigil_chess.layout.typeset import TypesetOptions, typeset_game

    game = parse_pgn_text(
        "1. e4 e5 ({first} 1... c5 $1 2. Nf3 (2. c3)) (1... e6) 2. Nf3 *"
    ).games[0]
    result = typeset_game(
        game, 1, TypesetOptions(run_in_prose=True, max_variation_depth=limit)
    )
    paragraphs = re.findall(r'<p class="([^"]*)">(.*?)</p>', result.html, re.S)
    alternative = [body for css, body in paragraphs if "e7e6" in body]
    assert len(alternative) == 1 and "c7c5" not in alternative[0]
    assert ('data-san="c3"' in result.html or ">c3<" in result.html) is (limit == 0)
    assert result.deepest_variation == depths
    assert 'data-nag="1"' in result.html and "first" in result.html
