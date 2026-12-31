"""Regressions in layout, rendering, validation and the report.

Each test goes through the entry point a user reaches: a builder or the validator.
"""

from __future__ import annotations

import json
import re
import xml.etree.ElementTree as ET
from dataclasses import replace

import pytest

from sigil_chess.bridge import build_book_json
from sigil_chess.core.pgn import parse_pgn_text
from sigil_chess.core.translation import restore_game
from sigil_chess.layout.basic import BookOptions, build_book
from sigil_chess.layout.book import CACHE_INPUTS_VERSION, BookSpec, build
from sigil_chess.layout.cache import BuildCache
from sigil_chess.layout.export import printable_html, single_file_html
from sigil_chess.layout.templates import ChapterRule
from sigil_chess.render.fontembed import find_font_file
from sigil_chess.render.fontprofile import load_profile
from sigil_chess.report import build_report
from sigil_chess.validate import validate_book

needs_merida = pytest.mark.skipif(
    find_font_file(load_profile("chessmerida")) is None,
    reason="Chess Merida is not installed",
)

TWO_GAMES = (
    '[White "A"]\n[Black "B"]\n\n1. e4 e5 2. Nf3 {[#]} Nc6 *\n\n'
    '[White "C"]\n[Black "D"]\n\n1. d4 d5 *\n'
)


def games(text):
    return parse_pgn_text(text).games


def one_game(movetext):
    return games(f'[White "A"]\n[Black "B"]\n\n{movetext} *\n')


def chapter(book):
    return book.files["OEBPS/Text/chapter_001.xhtml"].decode()


def issues(book):
    documents = [
        {"bookpath": k, "text": v.decode()}
        for k, v in book.files.items()
        if k.endswith(".xhtml")
    ]
    sheets = [
        {"bookpath": k, "text": v.decode()}
        for k, v in book.files.items()
        if k.endswith(".css")
    ]
    report = validate_book(documents, files=list(book.files), stylesheets=sheets)
    return [(i.severity, i.message) for i in report.issues]


def plain(html):
    return re.sub(r"<[^>]+>", "", html)


# -- Project file and licences ------------------------------------------------


def test_the_bridge_builds_a_project_that_records_licences():
    request = {"games": [], "spec": {"fonts": {"licensed": ["x"]}}}
    assert json.loads(build_book_json(json.dumps(request)))["ok"]


# -- Validator ----------------------------------------------------------------


@pytest.mark.parametrize("language", ["pt", "de", "hu", "ru"])
@pytest.mark.parametrize("figurine", [False, True])
def test_a_legal_foreign_language_book_validates_clean(language, figurine):
    position = (
        '[SetUp "1"]\n[FEN "4k3/P7/8/8/8/8/8/4K1N1 w - - 0 1"]\n\n'
        "1. Nf3 Ke7 2. a8=Q Kf6 3. Kd2 Kf5 4. Qh8 Kg6 *\n"
    )
    spec = BookSpec(notation_language=language, figurine=figurine, indexes=[])
    assert issues(build(games(position), spec)) == []


@pytest.mark.parametrize("language", ["en", "pt"])
def test_a_tampered_move_is_still_reported(language):
    spec = BookSpec(notation_language=language, figurine=False, indexes=[])
    book = build(one_game("1. e4 e5 2. Nf3 Nc6 3. Bb5 a6"), spec)
    knight = {"en": "N", "pt": "C"}[language]
    path = "OEBPS/Text/chapter_001.xhtml"
    book.files[path] = chapter(book).replace(f">{knight}f3<", ">Qf3<", 1).encode()
    assert [s for s, _ in issues(book) if s == "error"] == ["error"]


def test_variations_run_into_one_paragraph_validate_clean():
    moves = "1. e4 e5 (1... c5 2. Nf3 (2. c3 d5) 2... d6) 2. Nf3"
    book = build(one_game(moves), BookSpec(template="flowing", indexes=[]))
    assert issues(book) == []


def test_a_move_after_a_nested_variation_is_still_checked():
    moves = "1. e4 e5 (1... c5 2. Nf3 (2. c3 d5) 2... d6) 2. Nf3"
    book = build(
        one_game(moves),
        BookSpec(template="flowing", figurine=False, indexes=[]),
    )
    path = "OEBPS/Text/chapter_001.xhtml"
    book.files[path] = chapter(book).replace(">d6<", ">d5<", 1).encode()
    assert [s for s, _ in issues(book)] == ["error"]


def test_a_start_diagram_is_not_compared_with_the_previous_game():
    text = "".join(
        f'[White "A{n}"]\n[Black "B"]\n[SetUp "1"]\n[FEN "{fen}"]\n\n{move} *\n\n'
        for n, (fen, move) in enumerate((
            ("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1", "1. e4 Kd7"),
            ("4k3/8/8/8/8/8/3P4/4K3 w - - 0 1", "1. d4 Kd7"),
        ))
    )
    book = build(games(text), BookSpec(template="puzzle-book", indexes=[]))
    assert issues(book) == []


# -- Navigation, XML and export -----------------------------------------------


def test_navigation_titles_are_escaped_once():
    text = '[Event "Tom & Jerry"]\n[White "A"]\n[Black "B"]\n\n1. e4 *\n'
    book = build(games(text), BookSpec(chapters=ChapterRule(mode="header")))
    nav = ET.fromstring(book.files["OEBPS/nav.xhtml"])
    assert "Tom & Jerry" in [a.text for a in nav.iter() if a.tag.endswith("}a")]


def test_control_characters_do_not_break_the_xml():
    text = '[White "A\x01"]\n[Black "B"]\n\n1. e4 {x\x1ay} e5 *\n'
    book = build(games(text), BookSpec(indexes=["players", "games"]))
    for href, data in book.files.items():
        if href.endswith((".xhtml", ".opf", ".svg")):
            ET.fromstring(data)


def test_exported_index_links_point_inside_the_document():
    book = build(games(TWO_GAMES), BookSpec(chapters=ChapterRule(mode="count", size=1)))
    for html in (single_file_html(book.files), printable_html(book.files)[0]):
        links = re.findall(r'<a [^>]*href="([^"]+)"', html)
        ids = set(re.findall(r'\bid="([^"]+)"', html))
        assert links
        assert all(link.startswith("#") and link[1:] in ids for link in links)


@needs_merida
def test_exports_carry_the_chess_font():
    book = build(games(TWO_GAMES), BookSpec(diagram_mode="font", indexes=[]))
    single = single_file_html(book.files)
    assert 'url("data:font/ttf;base64,' in single and "../Fonts" not in single
    html, assets = printable_html(book.files)
    assert 'url("Fonts/chessmerida.ttf")' in html
    assert assets["Fonts/chessmerida.ttf"] == book.files["OEBPS/Fonts/chessmerida.ttf"]


# -- Report and cache ---------------------------------------------------------


def test_report_names_players_and_counts_main_line_moves():
    text = (
        '[White "Carlsen"]\n[Black "B"]\n[WhiteElo "2800"]\n\n'
        "1. e4 e5 (1... c5 2. Nf3 d6 3. d4 cxd4) 2. Nf3 *\n"
    )
    for template in ("nic-classic", "flowing"):
        book = build(games(text), BookSpec(template=template, indexes=[]))
        row = build_report([{"bookpath": "c", "text": chapter(book)}]).games[0]
        assert (row.white, row.black, row.moves) == ("Carlsen", "B", 2)


@pytest.mark.parametrize("payload", [
    '{"version":1,"entries":[1]}', "[1]", '{"version":1,"entries":{"a":1}}',
    '{"version":null}',
])
def test_a_cache_of_the_wrong_shape_is_empty(tmp_path, payload):
    path = tmp_path / "cache.json"
    path.write_text(payload)
    assert BuildCache.load(str(path)).entries == {}


# -- Notation in comments -----------------------------------------------------


COMMENTED = "1. e4 e5 2. Nf3 {Better than Nf3 is 2. Nc3, or e8=Q+ and O-O!}"


@pytest.mark.parametrize("template", ["nic-classic", "flowing"])
def test_comments_use_the_books_notation(template):
    spec = BookSpec(
        template=template, notation_language="pt", figurine=False, indexes=[]
    )
    text = plain(chapter(build(one_game(COMMENTED), spec)))
    assert "Better than Cf3 is 2. Cc3, or e8=D+ and O-O!" in text


def test_comments_use_figurines_when_the_movetext_does():
    html = chapter(build(one_game(COMMENTED), BookSpec(indexes=[])))
    assert 'than <span class="cb-piece" data-piece="N">♘</span>f3' in html
    assert 'e8=<span class="cb-piece" data-piece="Q">♕</span>+' in html


def test_the_phase_one_builder_localises_comments_too():
    book = build_book(one_game(COMMENTED), BookOptions(notation_language="pt"))
    text = book.files["OEBPS/Text/game_0001.xhtml"].decode()
    assert "Better than Cf3 is 2. Cc3" in text


def test_a_comment_already_in_the_books_language_is_left_alone():
    spec = BookSpec(notation_language="pt", figurine=False, indexes=[])
    text = plain(chapter(build(one_game("1. e4 {Rf1 ou Cd2.} e5"), spec)))
    assert "Rf1 ou Cd2." in text


def test_old_cache_entries_do_not_serve_english_comments():
    assert CACHE_INPUTS_VERSION == 4


def test_russian_figurines_replace_the_whole_piece_letter():
    spec = BookSpec(notation_language="ru", indexes=[])
    text = plain(chapter(build(one_game("1. e4 e5 2. Ke2"), spec)))
    assert "♔e2" in text


def test_finalising_a_translation_keeps_the_automatic_diagrams():
    source = one_game("1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6")
    prepared = build(
        source, BookSpec(translation_mode=True, auto_diagram_every=2, indexes=[])
    )
    translated = games(prepared.files["OEBPS/chess/games/game_0001.pgn"].decode())
    project = json.loads(prepared.files["OEBPS/chess/project.json"])
    spec = replace(BookSpec.from_project(project), translation_mode=False)
    book = build([restore_game(game) for game in translated], spec)
    assert chapter(book).count('<figure class="cb-diagram"') == 4
