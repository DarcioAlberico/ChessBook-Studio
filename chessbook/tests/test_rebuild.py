"""Tests for the incremental rebuild, the new indexes and the BuildBook plugin.

The load-bearing claim of the cache is that it changes *how long* a build takes
and nothing else, so most of these tests assert byte-identity between a cached
and an uncached build. A cache that is merely fast is worthless; one that
produces a different book is worse than none.
"""

from __future__ import annotations

import copy
import importlib.util
import json
import re
import xml.etree.ElementTree as ET
from pathlib import Path

import pytest

from sigil_chess.core.game import DiagramRequest, Game
from sigil_chess.core.pgn import read_pgn_file
from sigil_chess.layout.book import BookSpec, build
from sigil_chess.layout.cache import (
    CACHE_VERSION,
    BuildCache,
    CacheEntry,
    GameFacts,
    game_digest,
)
from sigil_chess.layout.indexes import (
    INDEX_KINDS,
    build_endgames_index,
    build_index,
    build_positions_index,
    build_themes_index,
)
from sigil_chess.layout.templates import (
    ChapterRule,
    available_templates,
    load_template,
)

CORPUS = Path(__file__).parent / "corpus" / "pgn"
PLUGIN = Path(__file__).parents[1] / "plugins" / "BuildBook" / "plugin.py"

ALL_INDEXES = list(INDEX_KINDS)


@pytest.fixture(scope="module")
def corpus() -> list[Game]:
    collected: list[Game] = []
    for name in ("01_simple.pgn", "02_nested_variations.pgn", "03_comments_and_nags.pgn"):
        path = CORPUS / name
        if path.is_file():
            collected.extend(read_pgn_file(str(path)).games)
    assert collected, "no corpus games"
    return collected


@pytest.fixture
def games(corpus) -> list[Game]:
    return copy.deepcopy(corpus)


def spec(**overrides) -> BookSpec:
    settings = {"title": "Test", "indexes": ALL_INDEXES}
    settings.update(overrides)
    return BookSpec(**settings)


# --------------------------------------------------------------------------
# The cache changes speed, not output
# --------------------------------------------------------------------------


def test_a_cached_build_is_byte_identical_to_an_uncached_one(games, corpus):
    plan = spec()
    plain = build(games, plan)
    cached = build(copy.deepcopy(corpus), plan, cache=BuildCache())
    assert plain.files == cached.files


def test_a_warm_build_is_byte_identical_to_a_cold_one(corpus):
    plan = spec()
    cache = BuildCache()
    cold = build(copy.deepcopy(corpus), plan, cache=cache)
    warm = build(copy.deepcopy(corpus), plan, cache=cache)
    assert cold.files == warm.files
    assert warm.cache_stats["misses"] == 0
    assert warm.reused_games == len(corpus)


def test_the_first_build_hits_nothing(games):
    result = build(games, spec(), cache=BuildCache())
    assert result.cache_stats == {"hits": 0, "misses": len(games), "entries": len(games)}


def test_editing_one_game_rebuilds_only_that_game(corpus):
    plan = spec()
    cache = BuildCache()
    build(copy.deepcopy(corpus), plan, cache=cache)

    edited = copy.deepcopy(corpus)
    edited[0].headers["White"] = "Somebody Else"
    result = build(edited, plan, cache=cache)

    assert result.cache_stats["misses"] == 1
    assert result.cache_stats["hits"] == len(corpus) - 1


def test_an_edited_game_actually_changes_the_book(corpus):
    plan = spec()
    cache = BuildCache()
    before = build(copy.deepcopy(corpus), plan, cache=cache)

    edited = copy.deepcopy(corpus)
    edited[0].headers["White"] = "Somebody Else"
    after = build(edited, plan, cache=cache)

    assert before.files != after.files
    assert b"Somebody Else" in after.files["OEBPS/Text/chapter_001.xhtml"]


@pytest.mark.parametrize(
    "change",
    [
        {"template": "informator"},
        {"diagram_size_mm": 55.0},
        {"figurine": False},
        {"notation_language": "pt"},
        {"diagram_orientation": "black"},
        {"auto_diagram_every": 6},
        {"classify_eco": "always"},
    ],
)
def test_changing_an_option_invalidates_every_game(corpus, change):
    cache = BuildCache()
    build(copy.deepcopy(corpus), spec(), cache=cache)
    result = build(copy.deepcopy(corpus), spec(**change), cache=cache)
    assert result.cache_stats["hits"] == 0


def test_retitling_the_book_does_not_invalidate_any_game(corpus):
    """A game's section does not print the book's title, so it must not be
    part of the game's key — otherwise renaming a book costs a full rebuild."""
    cache = BuildCache()
    build(copy.deepcopy(corpus), spec(), cache=cache)
    result = build(copy.deepcopy(corpus), spec(title="A Different Title"), cache=cache)
    assert result.cache_stats["misses"] == 0


def test_reordering_games_invalidates_them(corpus):
    """Game numbers are printed and linked, so a game that moved really did
    change, even though its moves did not."""
    if len(corpus) < 2:
        pytest.skip("needs at least two games")
    cache = BuildCache()
    build(copy.deepcopy(corpus), spec(), cache=cache)
    reordered = list(reversed(copy.deepcopy(corpus)))
    result = build(reordered, spec(), cache=cache)
    assert result.cache_stats["misses"] > 0


def test_the_cache_does_not_grow_without_bound(corpus):
    cache = BuildCache()
    build(copy.deepcopy(corpus), spec(), cache=cache)
    for run in range(3):
        edited = copy.deepcopy(corpus)
        edited[0].headers["Annotator"] = f"Run {run}"
        build(edited, spec(), cache=cache)
    assert len(cache.entries) == len(corpus)


# --------------------------------------------------------------------------
# Cache persistence
# --------------------------------------------------------------------------


def test_a_cache_survives_a_round_trip_through_disk(corpus, tmp_path):
    plan = spec()
    path = str(tmp_path / "nested" / "cache.json")
    cache = BuildCache()
    build(copy.deepcopy(corpus), plan, cache=cache)
    cache.save(path)

    reloaded = BuildCache.load(path)
    result = build(copy.deepcopy(corpus), plan, cache=reloaded)
    assert result.cache_stats["misses"] == 0


def test_a_reloaded_cache_still_produces_the_same_book(corpus, tmp_path):
    plan = spec()
    path = str(tmp_path / "cache.json")
    cold = build(copy.deepcopy(corpus), plan)
    cache = BuildCache()
    build(copy.deepcopy(corpus), plan, cache=cache)
    cache.save(path)
    warm = build(copy.deepcopy(corpus), plan, cache=BuildCache.load(path))
    assert cold.files == warm.files


def test_a_missing_cache_file_is_an_empty_cache(tmp_path):
    assert BuildCache.load(str(tmp_path / "nope.json")).entries == {}


def test_a_corrupt_cache_file_is_an_empty_cache(tmp_path):
    path = tmp_path / "cache.json"
    path.write_text("{not json at all", encoding="utf-8")
    assert BuildCache.load(str(path)).entries == {}


def test_a_cache_from_another_version_is_discarded():
    payload = {"version": CACHE_VERSION + 99, "entries": {"k": {"html": "x"}}}
    assert BuildCache.from_dict(payload).entries == {}


def test_a_cache_entry_round_trips():
    entry = CacheEntry(
        html="<p/>",
        diagrams={"Images/dg_ab.svg": "<svg/>"},
        diagram_count=1,
        eco="C67",
        opening_name="Berlin",
        facts=GameFacts(eco="C67", opening_name="Berlin"),
    )
    assert CacheEntry.from_dict(entry.to_dict()) == entry


# --------------------------------------------------------------------------
# The digest
# --------------------------------------------------------------------------


def test_the_digest_is_stable_across_calls(games):
    assert game_digest(games[0]) == game_digest(games[0])


def test_the_digest_ignores_a_derived_eco(games):
    """The builder writes ``eco`` back onto the game. If that fed the digest,
    building the same games twice in one session would never hit."""
    game = games[0]
    before = game_digest(game)
    game.eco = "B90"
    game.opening_name = "Najdorf"
    assert game_digest(game) == before


def test_the_digest_notices_an_eco_tag_in_the_source(games):
    game = games[0]
    before = game_digest(game)
    game.headers["ECO"] = "B90"
    assert game_digest(game) != before


def test_the_digest_notices_a_changed_move(games):
    game = games[0]
    before = game_digest(game)
    game.moves[0].comment_after = "A new note."
    assert game_digest(game) != before


# --------------------------------------------------------------------------
# Facts feed the indexes without changing them
# --------------------------------------------------------------------------


def test_supplying_facts_does_not_change_an_index(games):
    facts = [GameFacts.derive(game) for game in games]
    for kind in ("openings", "endgames", "themes"):
        assert build_index(kind, games) == build_index(kind, games, facts=facts)


def test_facts_must_be_parallel_to_games(games):
    with pytest.raises(ValueError, match="parallel"):
        build_index("openings", games, facts=[GameFacts()])


def test_game_facts_round_trip(games):
    facts = GameFacts.derive(games[0])
    assert GameFacts.from_dict(facts.to_dict()) == facts


# --------------------------------------------------------------------------
# The three new indexes
# --------------------------------------------------------------------------


@pytest.mark.parametrize("kind", ALL_INDEXES)
def test_every_index_is_well_formed_xhtml(games, kind):
    ET.fromstring(build_index(kind, games))


def test_the_endgame_index_accounts_for_every_game(games):
    entries = build_endgames_index(games)
    numbered = {n for entry in entries for n, _role in entry.references}
    assert numbered == set(range(1, len(games) + 1))


def test_the_endgame_index_groups_under_families(games):
    entries = build_endgames_index(games)
    assert any(entry.is_heading for entry in entries) or all(
        entry.data.get("family") == "none" for entry in entries
    )


def test_a_heading_carries_no_references():
    endings = [
        Game(start_fen="8/5pk1/8/8/8/8/5PK1/4R3 w - - 0 1"),
        Game(start_fen="8/8/4k3/8/8/4K3/4P3/8 w - - 0 1"),
    ]
    for entry in build_endgames_index(endings):
        if entry.is_heading:
            assert entry.references == []


def test_the_endgame_index_carries_the_material_as_data():
    entries = build_endgames_index([Game(start_fen="8/5pk1/8/8/8/8/5PK1/4R3 w - - 0 1")])
    codes = [e.data.get("material") for e in entries if not e.is_heading]
    assert "R+P vs P" in codes


def test_the_theme_index_records_where_a_theme_came_from(games):
    marked = copy.deepcopy(games)
    marked[0].headers["Theme"] = "Fork"
    entries = build_themes_index(marked)
    forks = [e for e in entries if e.data.get("theme") == "fork"]
    assert forks and forks[0].data["origin"] == "manual"


def test_the_theme_index_can_be_restricted_to_what_a_human_marked(games):
    marked = copy.deepcopy(games)
    marked[0].headers["Theme"] = "Fork"
    entries = build_themes_index(marked, derive=False)
    assert {e.data.get("theme") for e in entries if not e.is_heading} == {"fork"}


def test_the_position_index_keys_on_zobrist_not_fen():
    """Two games reaching the same position by different move orders must
    collapse onto one entry — that is the cross-reference a reader cannot
    build by hand."""
    first = _diagram_game(["d4", "Nf6", "c4", "e6", "Nc3"])
    second = _diagram_game(["c4", "e6", "Nc3", "Nf6", "d4"])
    entries = build_positions_index([first, second])
    assert len(entries) == 1
    assert [n for n, _role in entries[0].references] == [1, 2]


def test_the_position_index_carries_fen_and_zobrist():
    entries = build_positions_index([_diagram_game(["e4"])])
    assert len(entries) == 1
    data = entries[0].data
    assert data["fen"].startswith("rnbqkbnr/")
    assert len(data["zobrist"]) == 16
    assert data["stm"] == "b"


def test_the_position_index_only_covers_positions_the_book_shows():
    """Indexing every position would be eight thousand entries for a hundred
    games and useless in print."""
    game = _diagram_game(["e4", "e5", "Nf3"])
    assert len(game.moves) == 3
    assert len(build_positions_index([game])) == 1


def _diagram_game(sans: list[str]) -> Game:
    """A game with a diagram requested on its last move."""
    import chess

    board = chess.Board()
    game = Game(headers={"White": "A", "Black": "B"}, result="*")
    for ply, san in enumerate(sans, start=1):
        move = board.push_san(san)
        game.moves.append(
            _move(san, move.uci(), board.fen(), ply)
        )
    game.moves[-1].diagram = DiagramRequest(origin="manual")
    return game


def _move(san, uci, fen, ply):
    from sigil_chess.core.game import Move

    return Move(san=san, uci=uci, fen_after=fen, ply=ply)


# --------------------------------------------------------------------------
# The three new templates
# --------------------------------------------------------------------------


NEW_TEMPLATES = ("nic-yearbook", "quality-chess", "tournament-bulletin")


@pytest.mark.parametrize("identifier", NEW_TEMPLATES)
def test_the_new_templates_are_available(identifier):
    assert identifier in available_templates()


@pytest.mark.parametrize("identifier", available_templates())
def test_every_template_builds_a_well_formed_book(games, identifier):
    result = build(games, spec(template=identifier))
    for href, data in result.files.items():
        if href.endswith(".xhtml"):
            ET.fromstring(data)


@pytest.mark.parametrize("identifier", available_templates())
def test_no_template_invents_a_class(identifier):
    """The contract in MARKUP.md is frozen; a template that styles a class the
    markup never emits is a template styling nothing."""
    import re

    known = _contract_classes()
    used = set(re.findall(r"\.(cb-[a-z0-9-]+)", load_template(identifier).css))
    assert used <= known, f"{identifier} styles unknown classes: {sorted(used - known)}"


def _contract_classes() -> set[str]:
    """Every cb-* class the generators actually produce."""
    import re

    generators = Path(__file__).parents[1] / "rust/core/src/layout"
    found: set[str] = set()
    for name in ("typeset", "book", "indexes", "basic"):
        source = (generators / f"{name}.rs").read_text(encoding="utf-8")
        found |= set(re.findall(r"cb-[a-z0-9-]+", source))
    # The side a reference in an index is about.
    found |= {"cb-ref-white", "cb-ref-black"}
    # Depth classes are generated with a numeric suffix.
    found |= {f"cb-depth-{n}" for n in range(1, 10)}
    return found


@pytest.mark.parametrize("identifier", available_templates())
def test_every_template_declares_a_diagram_size(identifier):
    assert load_template(identifier).diagram_size_mm > 0


# --------------------------------------------------------------------------
# The book holds together
# --------------------------------------------------------------------------

OPF_NS = {"opf": "http://www.idpf.org/2007/opf"}


@pytest.mark.parametrize("identifier", available_templates())
def test_the_book_has_no_dangling_references(games, identifier):
    """Every spine entry, manifest href, index link and image src resolves.

    This is the failure the new indexes could plausibly introduce: an index
    numbering games one way while the chapters number them another produces a
    book that validates as XHTML and is broken to read.
    """
    result = build(games, spec(template=identifier, auto_diagram_every=6))
    files = result.files
    opf_path = next(k for k in files if k.endswith("content.opf"))
    base = opf_path.rsplit("/", 1)[0]
    opf = ET.fromstring(files[opf_path])

    manifest = {
        item.get("id"): item.get("href") for item in opf.find("opf:manifest", OPF_NS)
    }
    for href in manifest.values():
        assert f"{base}/{href}" in files, f"manifest lists a missing file: {href}"
    for item in opf.find("opf:spine", OPF_NS):
        assert item.get("idref") in manifest, f"spine references {item.get('idref')}"

    anchors = {
        f"{path.rsplit('/', 1)[1]}#{found}"
        for path, data in files.items()
        if path.endswith(".xhtml")
        for found in re.findall(r'id="([^"]+)"', data.decode("utf-8"))
    }
    for path, data in files.items():
        if not path.endswith(".xhtml"):
            continue
        text = data.decode("utf-8")
        for href in re.findall(r'href="([^"]+)"', text):
            if href.startswith(("http", "#")) or href.endswith(".css"):
                continue
            if "#" in href:
                assert href.split("/")[-1] in anchors, f"{path}: dangling {href}"
        for src in re.findall(r'src="([^"]+)"', text):
            target = f"{base}/{src.replace('../', '')}"
            assert target in files, f"{path}: missing image {src}"


# --------------------------------------------------------------------------
# Index numbering follows book order
# --------------------------------------------------------------------------


def test_index_numbers_follow_chapter_order_not_input_order(corpus):
    """With chapters grouped by a header, the builder reorders games. An index
    that numbered the input order would link every entry to the wrong game."""
    games = copy.deepcopy(corpus)
    if len(games) < 3:
        pytest.skip("needs at least three games")
    # Interleave two events so grouping genuinely reorders.
    for position, game in enumerate(games):
        game.headers["Event"] = "Alpha" if position % 2 == 0 else "Beta"
        game.headers["White"] = f"Player {position:02d}, X"

    result = build(games, spec(chapters=ChapterRule(mode="header", header="Event")))
    index = result.files["OEBPS/Text/index_games.xhtml"].decode("utf-8")

    # Grouping really did reorder: game 2 of the book is the one that was
    # third in the input, because the first chapter takes every "Alpha" game.
    entries = re.findall(r'<span class="cb-index-name">([^<]*)</span>', index)
    assert entries[1].startswith("Player 02")

    # And the link for that entry points at the chapter it actually landed in.
    href = re.search(r'href="([^"]*#game-002)"', index).group(1)
    chapter = result.files[f"OEBPS/Text/{href.split('#')[0]}"].decode("utf-8")
    assert 'id="game-002"' in chapter
    assert "Player 02" in chapter[chapter.index('id="game-002"'):]


# --------------------------------------------------------------------------
# The BuildBook plugin
# --------------------------------------------------------------------------


def load_plugin():
    spec_ = importlib.util.spec_from_file_location("buildbook_plugin", PLUGIN)
    module = importlib.util.module_from_spec(spec_)
    spec_.loader.exec_module(module)
    return module


class FakePrefs(dict):
    """Enough of Sigil's JSONPrefs for the plugin to run headless."""

    def __init__(self, directory):
        super().__init__()
        self.file_path = str(Path(directory) / "BuildBook.json")


class FakeBook:
    """A minimal BookContainer standing in for Sigil's.

    Only the calls BuildBook makes are implemented; anything else raising is a
    feature, since it means the plugin reached for an API this fake has not
    modelled and the test should say so.
    """

    def __init__(self, prefs, other=None, manifest=None):
        self._prefs = prefs
        self.other = dict(other or {})
        self.manifest = dict(manifest or {})  # id -> (href, mime, data)
        self.deleted: list[str] = []

    # -- prefs
    def getPrefs(self):
        return self._prefs

    def savePrefs(self, copy_):
        self._prefs = copy_

    # -- non-manifest files
    def readotherfile(self, href):
        return self.other[href]

    def writeotherfile(self, href, data):
        if href not in self.other:
            raise KeyError(href)
        self.other[href] = data

    def addotherfile(self, href, data):
        self.other[href] = data

    def deleteotherfile(self, href):
        self.other.pop(href, None)

    def other_iter(self):
        return list(self.other)

    # -- manifest files
    def addfile(self, ident, basename, data, mime=None, **_kw):
        self.manifest[ident] = (f"Text/{basename}", mime, data)

    def deletefile(self, ident):
        self.deleted.append(ident)
        self.manifest.pop(ident, None)

    def _iter(self, *mimes):
        for ident, (href, mime, _data) in list(self.manifest.items()):
            if mime in mimes:
                yield ident, href

    def text_iter(self):
        return self._iter("application/xhtml+xml")

    def readfile(self, ident):
        return self.manifest[ident][2]

    def writefile(self, ident, data):
        href, mime, _old = self.manifest[ident]
        self.manifest[ident] = (href, mime, data)

    def image_iter(self):
        return self._iter("image/svg+xml")

    def css_iter(self):
        return self._iter("text/css")


def make_book(tmp_path, pgn_name="03_comments_and_nags.pgn", project=None):
    pgn = (CORPUS / pgn_name).read_text(encoding="utf-8")
    other = {"chess/games/game_0001.pgn": pgn}
    if project is not None:
        other["chess/project.json"] = json.dumps(project)
    return FakeBook(FakePrefs(tmp_path), other=other)


def test_the_plugin_rebuilds_from_the_pgn_inside_the_book(tmp_path):
    plugin = load_plugin()
    book = make_book(tmp_path)
    assert plugin.run(book) == 0

    written = {href for href, _mime, _data in book.manifest.values()}
    assert any("chapter_" in href for href in written)
    assert any("index_" in href for href in written)


def test_the_plugin_honours_the_project_file(tmp_path):
    plugin = load_plugin()
    project = BookSpec(title="From Project", template="informator").to_project()
    book = make_book(tmp_path, project=project)
    assert plugin.run(book) == 0

    stylesheets = [
        data
        for href, mime, data in book.manifest.values()
        if mime == "text/css"
    ]
    assert stylesheets and "informator" in stylesheets[0]


def test_the_plugin_survives_an_unreadable_project_file(tmp_path, capsys):
    plugin = load_plugin()
    book = make_book(tmp_path)
    book.other["chess/project.json"] = "{ not json"
    assert plugin.run(book) == 0
    assert "could not be read" in capsys.readouterr().out


def test_the_plugin_deletes_only_what_it_generated(tmp_path):
    plugin = load_plugin()
    book = make_book(tmp_path)
    book.manifest.update(
        {
            "preface": ("Text/preface.xhtml", "application/xhtml+xml", "<html/>"),
            "chapter_001_xhtml": (
                "Text/chapter_001.xhtml",
                "application/xhtml+xml",
                "<html/>",
            ),
            "author_css": ("Styles/author.css", "text/css", "p{}"),
            "cover_svg": ("Images/cover.svg", "image/svg+xml", "<svg/>"),
            "dg_abc123_svg": ("Images/dg_abc123.svg", "image/svg+xml", "<svg/>"),
        }
    )
    plugin.run(book)

    assert "preface" not in book.deleted
    assert "author_css" not in book.deleted
    assert "cover_svg" not in book.deleted
    assert "chapter_001_xhtml" in book.deleted
    assert "dg_abc123_svg" in book.deleted


def test_the_plugin_reports_nothing_to_do_rather_than_crashing(tmp_path):
    plugin = load_plugin()
    book = FakeBook(FakePrefs(tmp_path))
    # No PGN in the book and no way to ask for one headlessly.
    plugin.ask_for_pgn = lambda _title, _start: ""
    assert plugin.run(book) == 1


def test_the_plugin_recovers_headers_from_xhtml_without_a_source_pgn(tmp_path, capsys):
    plugin = load_plugin()
    book = FakeBook(
        FakePrefs(tmp_path),
        manifest={
            "chapter": (
                "Text/chapter_001.xhtml",
                "application/xhtml+xml",
                '<p class="cb-name">CBH1_QSAmIEI</p>',
            )
        },
    )

    assert plugin.run(book) == 0
    assert "A &amp; B" in book.manifest["chapter"][2]
    assert "CBH1_" not in book.manifest["chapter"][2]
    assert "0 diagram(s) were recovered" in capsys.readouterr().out


def test_the_plugin_writes_a_cache_and_reuses_it(tmp_path, capsys):
    plugin = load_plugin()
    book = make_book(tmp_path)
    plugin.run(book)
    capsys.readouterr()

    cache_file = Path(tmp_path) / plugin.CACHE_NAME
    assert cache_file.is_file()

    plugin.run(make_book(tmp_path))
    output = capsys.readouterr().out
    assert "game(s) reused" in output
    assert "0 rebuilt" in output


def test_the_plugin_keeps_the_source_pgn_in_the_book(tmp_path):
    plugin = load_plugin()
    book = make_book(tmp_path)
    plugin.run(book)
    assert any(href.startswith("chess/games/") for href in book.other)
    assert "chess/project.json" in book.other


def test_the_plugin_never_writes_files_sigil_owns(tmp_path):
    plugin = load_plugin()
    book = make_book(tmp_path)
    plugin.run(book)
    hrefs = {href for href, _mime, _data in book.manifest.values()}
    assert not any("content.opf" in h or "META-INF" in h or "nav.xhtml" in h for h in hrefs)
    assert not any("META-INF" in h for h in book.other)
