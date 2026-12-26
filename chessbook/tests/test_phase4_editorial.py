"""Acceptance tests for the Phase 4 editorial output contract."""

from __future__ import annotations

import re

import pytest

from sigil_chess.core.pgn import read_pgn_file
from sigil_chess.layout.book import BookSpec, build
from sigil_chess.layout.templates import available_templates
from sigil_chess.render.fontembed import find_font_file
from sigil_chess.render.fontprofile import load_profile

CORPUS = "chessbook/tests/corpus/pgn/01_simple.pgn"

HAS_MERIDA = find_font_file(load_profile("chessmerida")) is not None
needs_merida = pytest.mark.skipif(not HAS_MERIDA, reason="Chess Merida is not installed")


@pytest.fixture(scope="module")
def games():
    return read_pgn_file(CORPUS).games


@pytest.mark.parametrize("template", available_templates())
def test_every_template_builds_a_complete_editorial_book(games, template):
    result = build(
        games,
        BookSpec(
            title="Editorial acceptance",
            author="ChessBook Studio",
            template=template,
            notation_language="pt",
            indexes=["players", "openings", "games", "endgames", "themes", "positions"],
            auto_diagram_every=4,
            diagram_mode="font-with-svg-fallback",
        ),
    )
    assert result.game_count == len(games)
    assert result.chapter_count >= 1
    assert result.diagram_count > 0
    assert any(name.endswith("index_players.xhtml") for name in result.files)
    assert any(name.endswith("index_positions.xhtml") for name in result.files)
    assert bool(result.embedded_fonts) == HAS_MERIDA

    xhtml = "\n".join(
        data.decode("utf-8")
        for name, data in result.files.items()
        if name.endswith(".xhtml")
    )
    assert 'class="cb-game"' in xhtml
    assert 'class="cb-diagram"' in xhtml
    assert 'data-fen="' in xhtml
    assert 'data-uci="' in xhtml


@needs_merida
@pytest.mark.parametrize(
    ("language", "piece"),
    [("en", "N"), ("pt", "C"), ("de", "S"), ("es", "C"), ("fr", "C")],
)
def test_notation_language_survives_into_the_text_markup(games, language, piece):
    result = build(
        games,
        BookSpec(
            notation_language=language,
            indexes=[],
            figurine=True,
            figurine_font=True,
            auto_diagram_every=0,
        ),
    )
    chapter = result.files["OEBPS/Text/chapter_001.xhtml"].decode("utf-8")
    assert f'data-piece="N">{piece}</span>' in chapter


@needs_merida
def test_hybrid_mode_contains_both_rendering_paths(games):
    embedded = build(
        games,
        BookSpec(diagram_mode="font-with-svg-fallback", indexes=[], auto_diagram_every=2),
    )
    content = "\n".join(
        data.decode("utf-8")
        for name, data in embedded.files.items()
        if name.endswith((".xhtml", ".css"))
    )
    assert embedded.embedded_fonts
    assert "@font-face" in content
    assert "cb-font-board" in content
    assert "cb-svg-fallback" in content


def test_hybrid_mode_without_the_font_falls_back_to_svg(games):
    no_font = build(
        games,
        BookSpec(
            diagram_mode="font-with-svg-fallback",
            indexes=[],
            auto_diagram_every=2,
            embed_font=False,
        ),
    )
    assert not no_font.embedded_fonts
    assert any("fall back to SVG" in warning for warning in no_font.warnings)


def test_all_indexes_have_stable_references(games):
    result = build(
        games,
        BookSpec(
            indexes=["players", "openings", "games", "endgames", "themes", "positions"],
            auto_diagram_every=2,
        ),
    )
    for name, data in result.files.items():
        if not name.endswith("index_games.xhtml"):
            continue
        text = data.decode("utf-8")
        hrefs = re.findall(r'href="([^"]+#game-\d+)"', text)
        assert hrefs
        for href in hrefs:
            chapter, anchor = href.split("#", 1)
            target = f"OEBPS/Text/{chapter}" if not chapter.startswith("OEBPS/") else chapter
            assert target in result.files
            assert f'id="{anchor}"' in result.files[target].decode("utf-8")
