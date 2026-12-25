"""Regressions in layout, rendering, validation, the report and the plugins.

Each test goes through the entry point a user reaches: a builder, the validator,
or a plugin run against a stand-in for Sigil's book container.
"""

from __future__ import annotations

import importlib.util
import json
import os
import re
import xml.etree.ElementTree as ET
from pathlib import Path

import pytest

from sigil_chess.bridge import build_book_json
from sigil_chess.core.pgn import parse_pgn_text
from sigil_chess.layout.basic import BookOptions, build_book
from sigil_chess.layout.book import CACHE_INPUTS_VERSION, BookSpec, build
from sigil_chess.layout.cache import BuildCache
from sigil_chess.layout.export import printable_html, single_file_html
from sigil_chess.layout.templates import ChapterRule
from sigil_chess.render.fontembed import find_font_file
from sigil_chess.render.fontprofile import load_profile
from sigil_chess.report import build_report
from sigil_chess.validate import validate_book

PLUGINS = Path(__file__).parents[1] / "plugins"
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


FOLDERS = {
    "application/xhtml+xml": "Text",
    "text/css": "Styles",
    "image/svg+xml": "Images",
    "font/ttf": "Fonts",
}


# -- A stand-in for Sigil's BookContainer -------------------------------------


def load(name):
    spec = importlib.util.spec_from_file_location(
        f"regression_{name}", PLUGINS / name / "plugin.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class Prefs(dict):
    file_path = ""


class Book:
    """Manifest and non-manifest files, with wrapper.py's uniqueness rules."""

    def __init__(self, manifest=None, other=None):
        self.manifest = dict(manifest or {})  # id -> (bookpath, mime, data)
        self.other = dict(other or {})
        self.prefs = Prefs(use_cache=False)

    def getPrefs(self):
        return self.prefs

    def savePrefs(self, prefs):
        pass

    def manifest_iter(self):
        for ident, (path, mime, _) in list(self.manifest.items()):
            yield ident, path.removeprefix("OEBPS/"), mime

    def _of(self, mime):
        return [(i, h) for i, h, m in self.manifest_iter() if m == mime]

    def text_iter(self):
        return self._of("application/xhtml+xml")

    def css_iter(self):
        return self._of("text/css")

    def image_iter(self):
        return self._of("image/svg+xml")

    def selected_iter(self):
        return []

    def id_to_mime(self, ident):
        return self.manifest[ident][1]

    def id_to_bookpath(self, ident):
        return self.manifest[ident][0]

    def basename_to_id(self, basename):
        for ident, (path, _, _) in self.manifest.items():
            if os.path.basename(path) == basename:
                return ident
        return None

    def readfile(self, ident):
        return self.manifest[ident][2]

    def writefile(self, ident, data):
        path, mime, _ = self.manifest[ident]
        self.manifest[ident] = (path, mime, data)

    def deletefile(self, ident):
        del self.manifest[ident]

    def addfile(self, ident, basename, data, mime=None):
        folder = FOLDERS.get(mime, "Misc")
        self.addbookpath(ident, f"OEBPS/{folder}/{basename}", data, mime)

    def addbookpath(self, ident, bookpath, data, mime=None):
        if ident in self.manifest:
            raise ValueError(f"Manifest Id is not unique: {ident}")
        if any(path == bookpath for path, _, _ in self.manifest.values()):
            raise ValueError(f"bookpath already exists: {bookpath}")
        self.manifest[ident] = (bookpath, mime, data)

    def other_iter(self):
        return list(self.other)

    def readotherfile(self, href):
        return self.other[href]

    def writeotherfile(self, href, data):
        if href not in self.other:
            raise ValueError(href)
        self.other[href] = data

    def addotherfile(self, href, data):
        if href in self.other:
            raise ValueError(href)
        self.other[href] = data

    def deleteotherfile(self, href):
        del self.other[href]


def rebuild(book, plugin=None):
    plugin = plugin or load("BuildBook")
    plugin._ask_for_settings = lambda spec, prefs: spec
    plugin.ask_for_pgn = lambda _title, start: ""
    return plugin.run(book)


def stored_games(book):
    """Every game held in a .pgn source anywhere in the book."""
    sources = list(book.other.items()) + [
        (path, data) for path, _, data in book.manifest.values()
    ]
    found = 0
    for path, data in sources:
        if path.endswith(".pgn"):
            text = data.decode() if isinstance(data, bytes) else data
            found += len(games(text))
    return found


# -- BuildBook ----------------------------------------------------------------


@needs_merida
def test_a_font_mode_book_can_be_rebuilt_twice():
    book = Book(other={
        "chess/games/game_0001.pgn": TWO_GAMES,
        "chess/project.json": json.dumps(
            {"schema": 1, "diagram_mode": "font", "figurine_font": True}
        ),
    })
    assert rebuild(book) == 0
    assert rebuild(book) == 0
    fonts = [p for p, m, _ in book.manifest.values() if m.startswith("font/")]
    assert sorted(fonts) == [
        "OEBPS/Fonts/chessmerida-figurine.ttf",
        "OEBPS/Fonts/chessmerida.ttf",
    ]


def test_an_authors_pgn_is_not_duplicated_by_each_rebuild():
    book = Book(other={"chess/games/mine.pgn": TWO_GAMES})
    for _ in range(3):
        assert rebuild(book) == 0
        assert stored_games(book) == 2


def test_a_source_the_parser_could_not_fully_read_is_kept(capsys):
    damaged = '[White "A"]\n[Black "B"]\n\n1. e4 Qz9 e5 *\n'
    book = Book(other={"chess/games/mine.pgn": damaged})
    assert rebuild(book) == 0
    kept = [v.decode() for k, v in book.other.items() if k.endswith(".orig")]
    assert kept == [damaged]
    assert stored_games(book) == 1
    assert "mine.pgn.orig" in capsys.readouterr().out


def test_games_and_settings_held_in_the_manifest_are_used():
    """Import PGN lists chess/ files in the manifest, and reads give bytes."""
    project = BookSpec(template="informator").to_project()
    book = Book(manifest={
        "g1": ("OEBPS/chess/games/game_0001.pgn", "application/x-chess-pgn",
               TWO_GAMES.encode()),
        "p": ("OEBPS/chess/project.json", "application/json",
              json.dumps(project).encode()),
    })
    for _ in range(2):
        assert rebuild(book) == 0
        assert stored_games(book) == 2
    assert not book.other
    sheet = next(d for _, m, d in book.manifest.values() if m == "text/css")
    assert "informator" in sheet


def test_a_failed_build_leaves_the_book_untouched():
    book = Book(
        manifest={"c": ("OEBPS/Text/chapter_001.xhtml", "application/xhtml+xml",
                        "<html/>")},
        other={"chess/games/mine.pgn": TWO_GAMES,
               "chess/project.json": json.dumps({"template": "no-such"})},
    )
    before = dict(book.manifest), dict(book.other)
    with pytest.raises(ValueError):
        rebuild(book)
    assert (book.manifest, book.other) == before


def test_cancelling_the_chooser_does_not_modify_the_book():
    built = build(one_game("1. e4 e5 2. Nf3"), BookSpec(keep_source=False, indexes=[]))
    book = Book(manifest={
        "c": ("OEBPS/Text/chapter_001.xhtml", "application/xhtml+xml",
              chapter(built)),
    })
    assert rebuild(book) == 1
    assert book.readfile("c") == chapter(built)


def _translated_chapter():
    """Two games of a translated book whose PGN is gone."""
    games_ = games("".join(
        f'[Event "Ev{n}"]\n[Site "S{n}"]\n[White "W{n}"]\n[Black "B{n}"]\n\n1. e4 e5 *\n\n'
        for n in (1, 2)
    ))
    return chapter(build(games_, BookSpec(translation_mode=True, keep_source=False, indexes=[])))


@pytest.mark.parametrize("damage", [
    lambda text: text,
    lambda text: text.replace("CBH2_", "CBH2 "),       # every token
    lambda text: text.replace("CBS2_", "CBS2_9", 1),   # the first game's snapshot
])
def test_each_game_recovers_its_own_headers(damage):
    book = Book(manifest={
        "c": ("OEBPS/Text/chapter_001.xhtml", "application/xhtml+xml",
              damage(_translated_chapter())),
    })
    assert rebuild(book) == 0
    text = book.readfile("c")
    shown = re.findall(r'<span class="cb-(?:name|event-name|site)">(.*?)</span>', text)
    assert shown == ["W1", "B1", "Ev1", "S1", "W2", "B2", "Ev2", "S2"]


@pytest.mark.parametrize("name", ["ImportPGN", "BuildBook"])
def test_a_utf8_pgn_picked_from_disk_keeps_its_accents(tmp_path, name):
    path = tmp_path / "accents.pgn"
    path.write_text(
        '[White "José Raúl Капабланка"]\n[Black "B"]\n\n1. e4 e5 *\n',
        encoding="utf-8",
    )
    plugin = load(name)
    plugin.ask_for_pgn = lambda _title, start: str(path)
    book = Book()
    if name == "BuildBook":
        plugin._ask_for_settings = lambda spec, prefs: spec
    assert plugin.run(book) == 0
    written = "".join(
        d if isinstance(d, str) else d.decode()
        for d in [*book.other.values(), *(v[2] for v in book.manifest.values())]
    )
    written = re.sub(r"&#(\d+);", lambda m: chr(int(m.group(1))), written)
    assert "José Raúl Капабланка" in written


# -- Project file and licences ------------------------------------------------


def test_recorded_font_licences_survive_a_rebuild():
    fonts = {"licensed": ["chess merida"]}
    book = Book(other={
        "chess/games/game_0001.pgn": TWO_GAMES,
        "chess/project.json": json.dumps(
            {"schema": 1, "template": "tiered", "fonts": fonts}
        ),
    })
    assert rebuild(book) == 0
    project = json.loads(book.other["chess/project.json"])
    assert (project["template"], project["fonts"]) == ("tiered", fonts)


def test_the_bridge_builds_a_project_that_records_licences():
    request = {"games": [], "spec": {"fonts": {"licensed": ["x"]}}}
    assert json.loads(build_book_json(json.dumps(request)))["ok"]


@pytest.mark.parametrize("where", ["manifest", "other"])
def test_validate_plugin_finds_the_recorded_licences(where):
    project = json.dumps({"fonts": {"licensed": ["chess merida"]}})
    if where == "manifest":
        book = Book(manifest={
            "p": ("OEBPS/chess/project.json", "application/json", project.encode())
        })
    else:
        book = Book(other={"chess/project.json": project})
    assert load("ValidateChess")._declared_licences(book) == ["chess merida"]


# -- InsertDiagram ------------------------------------------------------------


@pytest.mark.parametrize("body", [
    "<p>[[FEN: 4k3/8/8/8/8/8/8/4K3]]</p>",
    '<p class="x">Before [[FEN: 4k3/8/8/8/8/8/8/4K3]] after</p>',
    "<p>a <em>b [[FEN: 4k3/8/8/8/8/8/8/4K3]] c</em> d</p>",
    "<h2>Title [[FEN: 4k3/8/8/8/8/8/8/4K3]]</h2>",
])
def test_a_figure_never_lands_inside_a_paragraph(body):
    book = Book(manifest={
        "t": ("OEBPS/Text/a.xhtml", "application/xhtml+xml",
              f"<html><body>{body}</body></html>")
    })
    assert load("InsertDiagram").run(book) == 0
    root = ET.fromstring(book.readfile("t"))
    assert root.findall(".//figure")
    for tag in ("p", "h2"):
        assert not root.findall(f".//{tag}//figure")
    assert "[[FEN" not in book.readfile("t")
    assert plain(body).split("[[")[0] in plain(book.readfile("t"))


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


def test_figures_follow_the_text_they_were_written_after():
    body = (
        "<p><em>one [[FEN: 4k3/8/8/8/8/8/8/4K3]] two</em> three "
        "[[FEN: 4k3/8/8/8/8/8/8/3K4]]</p>"
    )
    book = Book(manifest={
        "t": ("OEBPS/Text/a.xhtml", "application/xhtml+xml",
              f"<html><body>{body}</body></html>")
    })
    assert load("InsertDiagram").run(book) == 0
    children = list(ET.fromstring(book.readfile("t")).find("body"))
    assert [c.tag for c in children] == ["p", "figure", "figure"]
    assert [c.get("data-fen").split()[0] for c in children[1:]] == [
        "4k3/8/8/8/8/8/8/4K3", "4k3/8/8/8/8/8/8/3K4",
    ]


def test_games_split_out_of_a_manifest_source_stay_in_the_manifest():
    """Export PGN reads the manifest; a game moved out of it would be lost to it."""
    book = Book(manifest={
        "g": ("OEBPS/chess/games/mine.pgn", "application/x-chess-pgn",
              TWO_GAMES.encode()),
    })
    assert rebuild(book) == 0
    assert stored_games(book) == 2
    assert not book.other
    assert sorted(p for p, _, _ in book.manifest.values() if "chess/" in p) == [
        "OEBPS/chess/games/game_0001.pgn",
        "OEBPS/chess/games/game_0002.pgn",
        "OEBPS/chess/project.json",
    ]


def test_finalising_a_translation_keeps_the_automatic_diagrams():
    source = one_game("1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6")
    prepared = build(
        source, BookSpec(translation_mode=True, auto_diagram_every=2, indexes=[])
    )
    book = Book(other={
        k.removeprefix("OEBPS/"): v.decode()
        for k, v in prepared.files.items()
        if k.startswith("OEBPS/chess/")
    })
    assert rebuild(book) == 0
    html = "".join(
        d for _, m, d in book.manifest.values() if m == "application/xhtml+xml"
    )
    assert html.count('<figure class="cb-diagram"') == 4
