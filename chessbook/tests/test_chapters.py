"""Changing the chapters of an open book, and the files a build puts in it."""

import re
import xml.etree.ElementTree as ET

import pytest

from sigil_chess.core.pgn import parse_pgn_text
from sigil_chess.layout.book import BookSpec, build
from sigil_chess.layout.chapters import (
    append_diagram,
    fill_placeholders,
    is_protected,
    restore_diagrams,
    restore_headers,
)
from sigil_chess.layout.package import (
    declared_licences,
    file_role,
    import_payload,
    place_file,
    safe_id,
)
from sigil_chess.render.svg import RenderOptions

KINGS = "4k3/8/8/8/8/8/8/4K3"
MARK = f"[[FEN: {KINGS}]]"


def filled(body):
    """The chapter with its diagrams, as a tree, and what was said of it."""
    chapter = fill_placeholders(f"<html><body>{body}</body></html>", RenderOptions())
    return ET.fromstring(chapter.text), chapter


@pytest.mark.parametrize("body", [
    f"<p>{MARK}</p>",
    f'<p class="x">Before {MARK} after</p>',
    f"<p>a <em>b {MARK} c</em> d</p>",
    f"<h2>Title {MARK}</h2>",
])
def test_a_figure_never_lands_inside_a_paragraph(body):
    root, chapter = filled(body)
    assert root.findall(".//figure") and "[[FEN" not in chapter.text
    for tag in ("p", "h2"):
        assert not root.findall(f".//{tag}//figure")
    before = re.sub(r"<[^>]+>", "", body).split("[[")[0]
    assert before in "".join(root.itertext())


def test_figures_follow_the_text_they_were_written_after():
    other = "4k3/8/8/8/8/8/8/3K4"
    root, _ = filled(f"<p><em>one {MARK} two</em> three [[FEN: {other}]]</p>")
    children = list(root.find("body"))
    assert [child.tag for child in children] == ["p", "figure", "figure"]
    assert [child.get("data-fen").split()[0] for child in children[1:]] == [KINGS, other]


def test_a_repeated_position_shares_its_drawing_and_an_unreadable_one_stays():
    _, chapter = filled(f"{MARK}{MARK}[[FEN: not a position]]")
    assert (chapter.placed, chapter.unreadable) == (2, ["not a position"])
    assert "[[FEN: not a position]]" in chapter.text
    [(name, svg)] = chapter.drawings.items()
    assert re.fullmatch(r"dg_\w+\.svg", name) and name in chapter.text
    ET.fromstring(svg)


def test_a_chapter_without_placeholders_has_nothing_to_fill():
    assert fill_placeholders("<p>e4</p>", RenderOptions()) is None


def test_a_diagram_goes_to_the_end_of_a_chapter():
    chapter = append_diagram("<body><p>x</p></body>", KINGS, RenderOptions())
    assert chapter.text.index("<p>x</p>") < chapter.text.index("<figure")
    with pytest.raises(ValueError):
        append_diagram("", "nonsense", RenderOptions())


# -- A translated book whose PGN is gone --------------------------------------


@pytest.mark.parametrize("damage", [
    lambda text: text,
    lambda text: text.replace("CBH2_", "CBH2 "),       # every token
    lambda text: text.replace("CBS2_", "CBS2_9", 1),   # the first game's snapshot
])
def test_each_game_recovers_its_own_headers_and_a_diagram(damage):
    games = parse_pgn_text("".join(
        f'[Event "Ev{n}"]\n[Site "S{n}"]\n[White "W{n}"]\n[Black "B{n}"]\n\n1. e4 e5 *\n\n'
        for n in (1, 2)
    )).games
    book = build(games, BookSpec(translation_mode=True, keep_source=False, indexes=[]))
    chapter = damage(book.files["OEBPS/Text/chapter_001.xhtml"].decode())
    assert is_protected(chapter)
    text, restored = restore_headers(chapter)
    shown = re.findall(r'<span class="cb-(?:name|event-name|site)">(.*?)</span>', text)
    assert shown == ["W1", "B1", "Ev1", "S1", "W2", "B2", "Ev2", "S2"]
    assert restored and restore_headers(text) == (text, 0)

    redrawn = restore_diagrams(text)
    assert redrawn.placed == 2 and redrawn.css
    assert redrawn.text.count("<figure") == text.count("<figure") + 2


# -- The files of a build -----------------------------------------------------


def test_built_files_are_placed_by_their_role():
    placed = place_file("OEBPS/Text/chapter_001.xhtml", "é".encode())
    assert (placed.path, placed.media_type, placed.data) == (
        "Text/chapter_001.xhtml", "application/xhtml+xml", "&#233;",
    )
    assert place_file("OEBPS/content.opf", b"") is None
    assert file_role(placed.path) == "generated"
    assert file_role("Text/preface.xhtml") == "author"
    assert file_role("chess/games/a.pgn") == "games"
    assert safe_id("chapter 1.xhtml") == "chapter_1_xhtml"


def test_an_imported_file_is_text_when_it_can_be():
    assert import_payload("chess/games/a.pgn", "é".encode()) == "é"
    assert import_payload("Fonts/a.ttf", b"\x00\xff") == b"\x00\xff"
    assert import_payload("a.css", "p{}") == "p{}"


def test_the_licences_come_from_the_project():
    assert declared_licences('{"fonts": {"licensed": ["chess merida"]}}') == ["chess merida"]
    assert declared_licences("{ not json") == []
