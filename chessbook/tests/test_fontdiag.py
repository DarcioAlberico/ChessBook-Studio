"""Tests for the chess-font diagram backend.

The board encodings these exercise were derived from the font files themselves
and confirmed by rendering the opening position; see
``chessbook/tools/derive_font_profile.py``. The tests here guard the reading of
that data, not the data itself.
"""

from __future__ import annotations

import xml.etree.ElementTree as ET
from pathlib import Path

import pytest
from font_oracle import cmap_subtables

from sigil_chess.core.fen import STARTING_FEN
from sigil_chess.core.pgn import read_pgn_file
from sigil_chess.layout import BookOptions, build_book
from sigil_chess.render.fontdiag import (
    FontDiagramOptions,
    css_for_profile,
    render_font_diagram,
)
from sigil_chess.render.fontembed import (
    find_font_file,
    profile_character_set,
    subset_font,
)
from sigil_chess.render.fontprofile import (
    FRAME_ROLES,
    ProfileError,
    available_profiles,
    load_profile,
    profile_from_dict,
)

CORPUS = Path(__file__).parent / "corpus" / "pgn"
MIDGAME = "r1bq1rk1/pp2ppbp/3p1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R w KQ - 0 9"
REFERENCE = "chessmerida"


def games(name: str = "03_comments_and_nags.pgn"):
    return read_pgn_file(str(CORPUS / name)).games


def font_installed(identifier: str) -> bool:
    try:
        return find_font_file(load_profile(identifier)) is not None
    except ProfileError:
        return False


needs_font = pytest.mark.skipif(
    not font_installed(REFERENCE), reason="the reference chess font is not installed"
)


# --------------------------------------------------------------------------
# Profiles
# --------------------------------------------------------------------------


def test_profiles_ship_with_the_package():
    assert len(available_profiles()) >= 10


def test_every_shipped_profile_is_complete_and_loadable():
    for identifier in available_profiles():
        profile = load_profile(identifier)
        assert profile.is_complete, identifier
        assert profile.confidence >= 0.999, identifier


def test_every_shipped_profile_has_a_full_frame():
    for identifier in available_profiles():
        profile = load_profile(identifier)
        assert profile.border_styles, identifier
        for style in profile.border_styles:
            frame = profile.border_style(style)
            assert set(frame) == set(FRAME_ROLES), f"{identifier}/{style}"


def test_reference_profile_matches_the_convention_confirmed_by_eye():
    profile = load_profile(REFERENCE)
    assert profile.square("P", True) == "p"  # white pawn, light square
    assert profile.square("P", False) == "P"  # ... and on a dark one
    assert profile.square("k", True) == "l"  # black king, light square
    assert profile.square("k", False) == "L"
    assert profile.square(None, True) == " "
    assert profile.square(None, False) == "+"


def test_unknown_profile_is_reported_clearly():
    with pytest.raises(ProfileError, match="unknown font profile"):
        load_profile("no-such-font")


def test_profile_missing_a_shade_is_rejected():
    with pytest.raises(ProfileError, match="no dark squares"):
        profile_from_dict({"id": "broken", "squares": {"light": {"empty": " "}}})


def test_profile_missing_an_empty_square_is_rejected():
    with pytest.raises(ProfileError, match="no empty light square"):
        profile_from_dict({"id": "broken", "squares": {"light": {}, "dark": {}}})


def test_flat_border_maps_from_older_profiles_still_load():
    profile = profile_from_dict(
        {
            "id": "legacy",
            "squares": {"light": {"empty": " "}, "dark": {"empty": "+"}},
            "border": dict.fromkeys(FRAME_ROLES, "x"),
        }
    )
    assert profile.border_styles == ["thin"]


def test_asking_for_a_missing_border_weight_gives_the_nearest_one():
    profile = load_profile(REFERENCE)
    assert profile.border_style("no-such-weight") is not None
    assert profile.border_style("none") is None


def test_unknown_piece_is_reported_not_guessed():
    with pytest.raises(ProfileError, match="no character for"):
        load_profile(REFERENCE).square("X", True)


# --------------------------------------------------------------------------
# Rendering
# --------------------------------------------------------------------------


def test_starting_position_matches_the_board():
    result = render_font_diagram(
        STARTING_FEN, FontDiagramOptions(profile=REFERENCE, border="none")
    )
    assert result.rows == [
        "tMvWlVmT",  # black pieces, a8 light
        "OoOoOoOo",
        " + + + +",
        "+ + + + ",
        " + + + +",
        "+ + + + ",
        "pPpPpPpP",
        "RnBqKbNr",  # white pieces, a1 dark
    ]


def test_a1_is_dark_and_h1_is_light():
    rows = render_font_diagram(
        "8/8/8/8/8/8/8/8 w - - 0 1",
        FontDiagramOptions(profile=REFERENCE, border="none"),
    ).rows
    assert rows[7][0] == "+"  # a1
    assert rows[7][7] == " "  # h1
    assert rows[0][0] == " "  # a8
    assert rows[0][7] == "+"  # h8


def test_thin_frame_wraps_the_board():
    rows = render_font_diagram(
        STARTING_FEN, FontDiagramOptions(profile=REFERENCE, border="thin")
    ).rows
    assert len(rows) == 10
    assert rows[0] == "1222222223"
    assert rows[-1] == "7888888889"
    assert all(row[0] == "4" and row[-1] == "5" for row in rows[1:-1])


def test_thick_frame_is_a_different_set():
    thin = render_font_diagram(
        STARTING_FEN, FontDiagramOptions(profile=REFERENCE, border="thin")
    ).rows
    thick = render_font_diagram(
        STARTING_FEN, FontDiagramOptions(profile=REFERENCE, border="thick")
    ).rows
    assert thin[0] != thick[0]
    assert len(thin) == len(thick) == 10


def test_no_frame_gives_eight_rows():
    rows = render_font_diagram(
        STARTING_FEN, FontDiagramOptions(profile=REFERENCE, border="none")
    ).rows
    assert len(rows) == 8
    assert all(len(row) == 8 for row in rows)


def test_flipping_reverses_the_board():
    normal = render_font_diagram(
        STARTING_FEN, FontDiagramOptions(profile=REFERENCE, border="none")
    ).rows
    flipped = render_font_diagram(
        STARTING_FEN,
        FontDiagramOptions(profile=REFERENCE, border="none", orientation="black"),
    ).rows
    assert flipped == [row[::-1] for row in reversed(normal)]


def test_every_shipped_profile_renders_a_board():
    for identifier in available_profiles():
        rows = render_font_diagram(
            MIDGAME, FontDiagramOptions(profile=identifier, border="none")
        ).rows
        assert len(rows) == 8 and all(len(r) == 8 for r in rows), identifier


def test_a_diagram_costs_a_couple_of_hundred_bytes():
    result = render_font_diagram(MIDGAME, FontDiagramOptions(profile=REFERENCE))
    assert len(result.text.encode("utf-8")) < 250


def test_rendering_is_deterministic():
    first = render_font_diagram(MIDGAME).text
    second = render_font_diagram(MIDGAME).text
    assert first == second


def test_cache_key_tracks_position_and_options():
    base = render_font_diagram(MIDGAME).cache_key
    assert base == render_font_diagram(MIDGAME).cache_key
    assert base != render_font_diagram(STARTING_FEN).cache_key
    assert base != render_font_diagram(
        MIDGAME, FontDiagramOptions(border="thick")
    ).cache_key


def test_unreadable_fen_raises():
    with pytest.raises(ValueError, match="8 ranks"):
        render_font_diagram("garbage")


def test_xhtml_is_well_formed_and_described():
    result = render_font_diagram(MIDGAME)
    fragment = result.to_xhtml()
    root = ET.fromstring(fragment)
    assert root.get("role") == "img"
    assert "White to move" in root.get("aria-label")
    # One element per rank, so the stylesheet can pin the leading exactly.
    assert len(root) == len(result.rows)


def test_markup_escapes_the_characters_that_would_break_xml():
    # The Marroquin frame uses " and < and & as ordinary board characters.
    fragment = render_font_diagram(
        MIDGAME, FontDiagramOptions(profile=REFERENCE, border="thick")
    ).to_xhtml()
    ET.fromstring(fragment)
    assert "&quot;" in fragment or "&amp;" in fragment or "&lt;" in fragment


def test_result_serializes_for_the_bridge():
    payload = render_font_diagram(MIDGAME).to_dict()
    assert payload["profile"] == REFERENCE
    assert len(payload["rows"]) == 10
    assert payload["characters"]


# --------------------------------------------------------------------------
# Stylesheet
# --------------------------------------------------------------------------


def test_css_pins_the_things_that_break_a_font_board():
    css = css_for_profile(load_profile(REFERENCE), font_href="../Fonts/x.ttf")
    assert "@font-face" in css
    assert "white-space: pre" in css  # or the light squares collapse
    assert "line-height: 1" in css  # or white bands appear between ranks
    assert "font-variant-ligatures: none" in css


def test_css_without_an_embedded_font_omits_the_face():
    assert "@font-face" not in css_for_profile(load_profile(REFERENCE))


# --------------------------------------------------------------------------
# Embedding
# --------------------------------------------------------------------------


def test_character_set_covers_squares_and_frame():
    profile = load_profile(REFERENCE)
    characters = profile_character_set(profile)
    for shade in ("light", "dark"):
        for char in profile.squares[shade].values():
            assert char in characters
    for style in profile.border_styles:
        for char in profile.borders[style].values():
            assert char in characters


def test_character_set_can_be_narrowed_to_one_frame():
    profile = load_profile(REFERENCE)
    assert len(profile_character_set(profile, border="thin")) < len(
        profile_character_set(profile)
    )


@needs_font
def test_subsetting_shrinks_the_font_and_keeps_the_glyphs():
    profile = load_profile(REFERENCE)
    path = find_font_file(profile)
    embedded = subset_font(
        path,
        profile_character_set(profile),
        symbol_encoded=profile.symbol_encoded,
        family=profile.family,
    )
    assert embedded.saving > 0.3
    assert embedded.media_type == "font/ttf"

    # The point of the exercise: the subset must be addressable with plain
    # characters, since that is how the CSS reaches it.
    from fontTools.ttLib import TTFont

    with TTFont(__import__("io").BytesIO(embedded.data)) as font:
        mapped = set()
        for table in font["cmap"].tables:
            mapped.update(table.cmap)
        for char in profile_character_set(profile):
            assert ord(char) in mapped, char


@needs_font
def test_subsetting_refuses_a_character_set_the_font_cannot_serve():
    profile = load_profile(REFERENCE)
    with pytest.raises(ValueError, match="disagree about encoding"):
        subset_font(
            find_font_file(profile), "一二三", symbol_encoded=False
        )


def _outline(glyphset, name: str) -> str:
    """A glyph's drawing, as a comparable value."""
    from fontTools.pens.recordingPen import RecordingPen

    pen = RecordingPen()
    glyphset[name].draw(pen)
    return repr(pen.value)


@pytest.mark.parametrize("identifier", sorted(available_profiles()))
def test_every_character_still_draws_what_it_drew_before_subsetting(identifier):
    """The subset must reach the same outlines, not merely have some.

    Everything else here checks that a character is *mapped*. A character
    mapped to the wrong glyph is the failure that matters, because it is
    invisible from the outside: the book builds, the font embeds, epubcheck
    passes, and the diagram shows a rook where a bishop stands. So the outline
    each character reaches is compared against the outline it reached in the
    font on disk.

    Glyph *names* cannot be compared: subsetting rewrites the ``post`` table,
    so a correct subset renames nearly every glyph. Comparing names reports all
    seventeen profiles as broken, which is how this test was wrong first.
    """
    import io

    from fontTools.ttLib import TTFont

    from sigil_chess.render.fontembed import SYMBOL_OFFSET

    profile = load_profile(identifier)
    path = find_font_file(profile)
    if path is None:
        pytest.skip(f"{identifier} font is not installed on this machine")

    characters = profile_character_set(profile)
    embedded = subset_font(path, characters, symbol_encoded=profile.symbol_encoded)

    source = TTFont(io.BytesIO(path.read_bytes()), fontNumber=0, ignoreDecompileErrors=True)
    before: dict[int, str] = {}
    for table in cmap_subtables(source) or []:
        for code, name in table.cmap.items():
            plain = code - SYMBOL_OFFSET if profile.symbol_encoded else code
            if 0 <= plain < 0x110000 and chr(plain) in characters:
                before.setdefault(plain, name)

    subset = TTFont(io.BytesIO(embedded.data), fontNumber=0)
    after = subset.getBestCmap()
    source_glyphs, subset_glyphs = source.getGlyphSet(), subset.getGlyphSet()

    for char in characters:
        assert ord(char) in after, f"{identifier}: {char!r} lost its mapping"
        if ord(char) not in before:
            continue
        assert _outline(subset_glyphs, after[ord(char)]) == _outline(
            source_glyphs, before[ord(char)]
        ), f"{identifier}: {char!r} draws a different glyph after subsetting"

    source.close()
    subset.close()


@needs_font
@pytest.mark.parametrize(
    "language, expected",
    [
        ("en", {"K": "K", "Q": "Q", "R": "R", "B": "B", "N": "N", "P": "P"}),
        ("pt", {"R": "K", "D": "Q", "T": "R", "B": "B", "C": "N", "P": "P"}),
    ],
)
def test_figurine_font_maps_each_letter_to_its_own_piece(language, expected):
    """``R`` is a rook in English and a rei in Portuguese.

    Both books print the letter ``R`` and each needs it to draw a different
    piece, which is why the figurine font is built per notation language rather
    than once. Nothing downstream could catch getting this wrong: the book
    builds, the font embeds, and the moves simply show the wrong pieces.
    """
    import io

    from fontTools.ttLib import TTFont

    from sigil_chess.core.san import figurine_letters
    from sigil_chess.render.fontembed import SYMBOL_OFFSET, figurine_font

    profile = load_profile(REFERENCE)
    path = find_font_file(profile)
    embedded = figurine_font(profile, path, figurine_letters(language))

    source = TTFont(io.BytesIO(path.read_bytes()), fontNumber=0, ignoreDecompileErrors=True)
    by_code: dict[int, str] = {}
    for table in cmap_subtables(source) or []:
        for code, name in table.cmap.items():
            by_code.setdefault(code, name)

    subset = TTFont(io.BytesIO(embedded.data), fontNumber=0)
    mapped = subset.getBestCmap()
    source_glyphs, subset_glyphs = source.getGlyphSet(), subset.getGlyphSet()

    for letter, piece in expected.items():
        square_char = profile.squares["light"][piece]
        code = ord(square_char) + (SYMBOL_OFFSET if profile.symbol_encoded else 0)
        assert ord(letter) in mapped, f"{language}: {letter!r} is not addressable"
        assert _outline(subset_glyphs, mapped[ord(letter)]) == _outline(
            source_glyphs, by_code[code]
        ), f"{language}: {letter!r} does not draw the white {piece}"

    source.close()
    subset.close()


def test_figurine_letters_drops_what_cannot_be_one_character():
    """Russian writes the king ``Кр`` and Dutch gives the pawn no letter.

    A cmap entry addresses a single character, so neither can be mapped.
    Taking the first letter of ``Кр`` would be worse than dropping it: Russian
    writes the *knight* ``К``, so the king's glyph would land on every knight
    move in the book.
    """
    from sigil_chess.core.san import figurine_letters

    russian = figurine_letters("ru")
    assert "К" not in russian or russian["К"] == "N"
    assert all(len(letter) == 1 for letter in russian)

    dutch = figurine_letters("nl")
    assert "" not in dutch
    assert dutch["P"] == "N"  # Dutch paard is the knight, not the pawn


@pytest.mark.parametrize("identifier", sorted(available_profiles()))
def test_every_shipped_profile_can_be_subset(identifier):
    """A profile this program offers must survive being embedded.

    Two of the shipped fonts carry a malformed Windows cmap subtable beside a
    sound Macintosh one. fontTools discards a character map as a unit, so both
    used to raise ``AttributeError`` out of ``subset_font`` -- past the
    ``ValueError`` the caller catches, which took down the whole book build
    rather than costing those diagrams their font.
    """
    profile = load_profile(identifier)
    path = find_font_file(profile)
    if path is None:
        pytest.skip(f"{identifier} font is not installed on this machine")

    embedded = subset_font(path, profile_character_set(profile), symbol_encoded=profile.symbol_encoded)
    assert embedded.size < embedded.original_bytes


# --------------------------------------------------------------------------
# In a book
# --------------------------------------------------------------------------


def test_unknown_diagram_mode_is_refused():
    with pytest.raises(ValueError, match="unknown diagram mode"):
        build_book(games(), BookOptions(diagram_mode="holograms"))


def test_svg_mode_ships_no_font():
    result = build_book(games(), BookOptions(diagram_mode="svg"))
    assert result.embedded_fonts == []
    assert not any(k.startswith("OEBPS/Fonts/") for k in result.files)


@needs_font
def test_font_mode_embeds_the_font_and_drops_the_images():
    result = build_book(games(), BookOptions(diagram_mode="font"))
    assert result.embedded_fonts == [REFERENCE]
    assert result.warnings == []
    assert any(k.startswith("OEBPS/Fonts/") for k in result.files)
    assert not any(k.endswith(".svg") for k in result.files)


@needs_font
def test_hybrid_mode_ships_both_and_the_css_that_chooses():
    result = build_book(
        games(), BookOptions(diagram_mode="font-with-svg-fallback")
    )
    assert result.embedded_fonts == [REFERENCE]
    assert any(k.endswith(".svg") for k in result.files)

    css = result.files["OEBPS/Styles/chessbook.css"].decode("utf-8")
    assert "@supports" in css
    assert ".cb-svg-fallback" in css

    chapter = result.files["OEBPS/Text/game_0001.xhtml"].decode("utf-8")
    assert 'data-mode="font-with-svg-fallback"' in chapter
    assert "cb-font-board" in chapter
    assert "cb-svg-fallback" in chapter


@needs_font
def test_every_chapter_stays_well_formed_in_every_mode():
    for mode in ("svg", "font", "font-with-svg-fallback"):
        result = build_book(games(), BookOptions(diagram_mode=mode))
        for href, data in result.files.items():
            if href.endswith((".xhtml", ".opf")):
                ET.fromstring(data)


def test_a_missing_font_degrades_to_a_warning_not_a_failure():
    # A profile whose font is not on this machine must still produce a book.
    result = build_book(
        games(),
        BookOptions(
            diagram_mode="font-with-svg-fallback", font_profile="chess-lucena"
        ),
    )
    assert result.files
    if not result.embedded_fonts:
        assert result.warnings
        assert any(k.endswith(".svg") for k in result.files)


def test_embedding_can_be_switched_off():
    result = build_book(
        games(), BookOptions(diagram_mode="font", embed_font=False)
    )
    assert result.embedded_fonts == []
    assert not any(k.startswith("OEBPS/Fonts/") for k in result.files)


@needs_font
def test_font_diagrams_are_far_smaller_when_positions_are_unique():
    # Repeated positions favour SVG, which deduplicates by content; a real book
    # has mostly unique positions, and that is where the font mode pays off.
    corpus = games("01_simple.pgn")
    svg = build_book(
        corpus, BookOptions(diagram_mode="svg", auto_diagram_every=2)
    ).total_bytes
    font = build_book(
        corpus, BookOptions(diagram_mode="font", auto_diagram_every=2)
    ).total_bytes
    assert font < svg
