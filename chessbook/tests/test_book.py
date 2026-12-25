"""Tests for the Phase 3 book builder: typography, indexes, chapters, persistence."""

from __future__ import annotations

import json
import xml.etree.ElementTree as ET
from pathlib import Path

import pytest

from sigil_chess.bridge import build_book_json
from sigil_chess.core.game import Game
from sigil_chess.core.pgn import read_pgn_file
from sigil_chess.core.players import (
    PlayerRegistry,
    normalise_name,
    sort_key,
)
from sigil_chess.layout.book import BookSpec, build
from sigil_chess.layout.indexes import (
    build_games_index,
    build_openings_index,
    build_players_index,
)
from sigil_chess.layout.templates import (
    ChapterRule,
    available_templates,
    load_template,
)
from sigil_chess.layout.typeset import TypesetOptions, typeset_game

CORPUS = Path(__file__).parent / "corpus" / "pgn"


def games(name: str = "03_comments_and_nags.pgn") -> list[Game]:
    return read_pgn_file(str(CORPUS / name)).games


def all_games() -> list[Game]:
    collected: list[Game] = []
    for name in ("01_simple.pgn", "02_nested_variations.pgn",
                 "03_comments_and_nags.pgn", "05_multiple_games.pgn"):
        collected.extend(games(name))
    return collected


# --------------------------------------------------------------------------
# Typography
# --------------------------------------------------------------------------


def test_white_moves_take_a_number_and_black_moves_do_not():
    html = typeset_game(games("01_simple.pgn")[0], 1).html
    assert '<span class="cb-movenum">1.</span>' in html
    # Printing "1…" after every white move is the tell of a generated book.
    assert html.count("…") == 0


def test_a_move_after_prose_restates_its_number():
    html = typeset_game(games()[0], 1).html
    assert "1…" in html  # after the comment following 1.e4!


def test_the_ellipsis_is_typographic_not_three_dots():
    html = typeset_game(games()[0], 1).html
    assert "1..." not in html
    assert "1…" in html


def test_assessment_symbols_are_joined_to_the_move_before_them():
    html = typeset_game(games()[0], 1).html
    # A word joiner keeps ⩲ from starting a line.
    assert "⁠<span class=\"cb-nag\"" in html


def test_nags_carry_their_codes_for_restyling():
    html = typeset_game(games()[0], 1).html
    assert 'data-nag="1"' in html
    assert 'data-nag="5 14"' in html


def test_figurine_is_marked_up_not_substituted():
    html = typeset_game(games("01_simple.pgn")[0], 1).html
    assert '<span class="cb-piece" data-piece="N">♘</span>f3' in html


def test_figurine_can_be_switched_off():
    html = typeset_game(
        games("01_simple.pgn")[0], 1, TypesetOptions(figurine=False)
    ).html
    assert "cb-piece" not in html
    assert ">Nf3<" in html


def test_font_figurine_keeps_the_move_readable_as_text():
    """The Informator look must not cost the book its text layer.

    Putting the chess font's own knight character into the markup would render
    correctly and break everything else: Chess Merida draws a knight for ``n``,
    so the document would read ``nf3``. Searching the book for the move, copying
    a line out of it and having it read aloud all work on that text, so the
    letter stays and the font is re-addressed instead.
    """
    html = typeset_game(
        games("01_simple.pgn")[0],
        1,
        TypesetOptions(figurine=True, figurine_font_family="Chess Merida Figurine"),
    ).html
    assert '<span class="cb-piece" data-piece="N">N</span>f3' in html
    assert "♘" not in html


def test_font_figurine_uses_the_letter_the_book_prints():
    html = typeset_game(
        games("01_simple.pgn")[0],
        1,
        TypesetOptions(
            figurine=True,
            notation_language="pt",
            figurine_font_family="Chess Merida Figurine",
        ),
    ).html
    assert '<span class="cb-piece" data-piece="N">C</span>f3' in html


def test_notation_language_reaches_the_page():
    html = typeset_game(
        games("01_simple.pgn")[0], 1, TypesetOptions(notation_language="pt", figurine=False)
    ).html
    assert ">Cf3<" in html


def test_variations_use_alternating_delimiters():
    result = typeset_game(games("02_nested_variations.pgn")[0], 1)
    assert result.deepest_variation >= 3
    assert "(" in result.html and "[" in result.html


def test_variations_can_be_folded_beyond_a_depth():
    deep = typeset_game(games("02_nested_variations.pgn")[0], 1)
    shallow = typeset_game(
        games("02_nested_variations.pgn")[0], 1,
        TypesetOptions(max_variation_depth=1),
    )
    assert shallow.deepest_variation < deep.deepest_variation
    assert len(shallow.html) < len(deep.html)


def test_every_move_carries_the_position_after_it():
    html = typeset_game(games("01_simple.pgn")[0], 1).html
    assert 'data-uci="e2e4"' in html
    assert "data-fen=" in html


def test_game_section_is_identified_and_tagged():
    html = typeset_game(games("01_simple.pgn")[0], 12).html
    assert 'id="game-012"' in html
    assert 'data-eco="C67"' in html
    assert 'data-result="1-0"' in html


def test_rating_precedes_the_name_so_floats_cannot_drop_it():
    html = typeset_game(games("01_simple.pgn")[0], 1).html
    assert html.index('class="cb-elo"') < html.index('class="cb-name"')


def test_placeholder_headers_are_not_printed():
    html = typeset_game(Game(headers={"White": "?", "Black": "-"}), 1).html
    assert "cb-player" not in html
    assert "?" not in html.split("cb-moves")[0]


def test_partial_dates_print_but_carry_no_machine_readable_stamp():
    with_full = typeset_game(Game(headers={"Date": "2024.08.24"}), 1).html
    with_partial = typeset_game(Game(headers={"Date": "2024.??.??"}), 1).html
    assert 'datetime="2024-08-24"' in with_full
    assert "2024.??.??" in with_partial
    assert "datetime=" not in with_partial


def test_typeset_output_is_well_formed():
    for game in all_games():
        ET.fromstring(typeset_game(game, 1).html)


# --------------------------------------------------------------------------
# Player names
# --------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("raw", "expected"),
    [
        ("Carlsen, Magnus", "Carlsen, Magnus"),
        ("Magnus Carlsen", "Carlsen, Magnus"),
        ("CARLSEN Magnus", "Carlsen, Magnus"),
        ("Carlsen,Magnus", "Carlsen, Magnus"),
        ("  Carlsen ,  Magnus  ", "Carlsen, Magnus"),
        ("Carlsen, M.", "Carlsen, M."),
        ("Carlsen", "Carlsen"),
        ("GM Carlsen, Magnus", "Carlsen, Magnus"),
    ],
)
def test_name_spellings_normalise(raw, expected):
    assert normalise_name(raw).display == expected


def test_placeholders_are_not_players():
    for raw in ("", "?", "-", "N.N."):
        assert not normalise_name(raw).is_known


def test_mixed_case_names_are_left_alone():
    assert normalise_name("McDonald, Ian").display == "McDonald, Ian"
    assert "van der Wiel" in normalise_name("van der Wiel, John").display


def test_an_initial_merges_with_the_full_forename():
    registry = PlayerRegistry()
    registry.add("Carlsen, M.")
    registry.add("Carlsen, Magnus")
    assert len(registry.all_names()) == 1
    # The fullest spelling wins.
    assert registry.canonical("Carlsen, M.").display == "Carlsen, Magnus"


def test_different_forenames_never_merge():
    registry = PlayerRegistry()
    registry.add("Polgar, Judit")
    registry.add("Polgar, Zsuzsa")
    assert len(registry.all_names()) == 2


def test_explicit_aliases_override_the_algorithm():
    registry = PlayerRegistry(aliases={"Carlsen, Magnus": ["The Mozart of Chess"]})
    registry.add("The Mozart of Chess")
    assert registry.canonical("The Mozart of Chess").display == "Carlsen, Magnus"


def test_accents_fold_for_sorting_but_not_for_display():
    name = normalise_name("Löwenthal, Johann")
    assert name.display.startswith("Löwenthal")
    assert sort_key(name)[0].startswith("lowenthal")


# --------------------------------------------------------------------------
# Indexes
# --------------------------------------------------------------------------


def test_players_index_lists_each_player_once_with_their_colours():
    entries = build_players_index(games("01_simple.pgn"))
    labels = [e.label for e in entries]
    assert "Carlsen, Magnus" in labels
    carlsen = next(e for e in entries if e.label == "Carlsen, Magnus")
    assert carlsen.references == [(1, "white")]


def test_players_index_is_sorted_by_surname():
    entries = build_players_index(all_games())
    assert [e.sort_on for e in entries] == sorted(e.sort_on for e in entries)


def test_players_index_merges_spellings():
    corpus = games("01_simple.pgn") * 2
    corpus[1].headers = dict(corpus[1].headers, White="Carlsen, M.")
    entries = build_players_index(corpus)
    carlsen = [e for e in entries if e.label.startswith("Carlsen")]
    assert len(carlsen) == 1
    assert len(carlsen[0].references) == 2


def test_openings_index_groups_under_volume_headings():
    entries = build_openings_index(games("01_simple.pgn"))
    # A reader scans this by ECO letter, so each volume gets a heading with no
    # references of its own, followed by its codes.
    assert entries[0].label.startswith("C ")
    assert entries[0].references == []
    assert any(e.label.startswith("C67") for e in entries)


def test_openings_index_accounts_for_every_game():
    corpus = all_games() + games("04_from_position.pgn")
    entries = build_openings_index(corpus)
    total = sum(len(e.references) for e in entries)
    assert total == len(corpus)


def test_a_game_with_no_opening_is_gathered_not_dropped():
    # The Réti study starts from a set-up position, so it has no opening at all.
    entries = build_openings_index(games("04_from_position.pgn"))
    assert [e.label for e in entries] == ["Unclassified"]


def test_games_index_follows_book_order():
    entries = build_games_index(all_games())
    assert [e.references[0][0] for e in entries] == list(range(1, len(all_games()) + 1))


def test_index_documents_are_well_formed():
    from sigil_chess.layout.indexes import build_index

    for kind in ("players", "openings", "games"):
        ET.fromstring(build_index(kind, all_games()))


def test_unknown_index_is_refused():
    from sigil_chess.layout.indexes import build_index

    with pytest.raises(ValueError, match="unknown index"):
        build_index("astrology", all_games())


# --------------------------------------------------------------------------
# Templates and chapters
# --------------------------------------------------------------------------


def test_templates_are_available_and_load():
    assert "nic-classic" in available_templates()
    for identifier in available_templates():
        template = load_template(identifier)
        assert template.css.strip()
        assert ".cb-game" in template.css


def test_unknown_template_is_refused():
    with pytest.raises(ValueError, match="unknown template"):
        load_template("comic-sans-chess")


def test_no_chapter_rule_gives_one_flat_sequence():
    assert len(ChapterRule(mode="none").group(all_games())) == 1


def test_grouping_by_header_follows_first_appearance_not_the_alphabet():
    corpus = all_games()
    grouped = ChapterRule(mode="header", header="Event").group(corpus)
    titles = [title for title, _ in grouped]
    assert titles != sorted(titles)
    assert sum(len(g) for _, g in grouped) == len(corpus)


def test_grouping_by_count_cuts_evenly():
    grouped = ChapterRule(mode="count", size=2).group(all_games())
    assert all(len(g) <= 2 for _, g in grouped)
    assert sum(len(g) for _, g in grouped) == len(all_games())


def test_unknown_chapter_rule_is_refused():
    with pytest.raises(ValueError, match="unknown chapter rule"):
        ChapterRule(mode="astrology").group(all_games())


# --------------------------------------------------------------------------
# The whole book
# --------------------------------------------------------------------------


@pytest.fixture(scope="module")
def book():
    return build(
        all_games(),
        BookSpec(
            title="Test Book",
            author="ChessBook",
            auto_diagram_every=6,
            chapters=ChapterRule(mode="header", header="Event"),
        ),
    )


def test_book_has_chapters_indexes_and_diagrams(book):
    assert book.chapter_count > 1
    assert book.index_count == 3
    assert book.diagram_count > 0
    assert book.unique_diagrams > 0


def test_every_document_in_the_book_is_well_formed(book):
    for href, data in book.files.items():
        if href.endswith((".xhtml", ".opf", ".xml", ".svg")):
            ET.fromstring(data)


def test_chapters_and_indexes_are_all_in_the_spine(book):
    opf = book.files["OEBPS/content.opf"].decode("utf-8")
    root = ET.fromstring(opf)
    ns = {"opf": "http://www.idpf.org/2007/opf"}
    refs = [i.get("idref") for i in root.findall(".//opf:spine/opf:itemref", ns)]
    assert sum("chapter_" in r for r in refs) == book.chapter_count
    assert sum("index_" in r for r in refs) == 3


def test_index_links_point_at_the_chapter_holding_the_game(book):
    index = book.files["OEBPS/Text/index_games.xhtml"].decode("utf-8")
    assert 'href="chapter_' in index
    assert "#game-001" in index


def test_the_source_pgn_travels_with_the_book(book):
    pgn_files = [k for k in book.files if k.startswith("OEBPS/chess/games/")]
    assert len(pgn_files) == book.game_count
    assert b"[Event " in book.files[sorted(pgn_files)[0]]


def test_the_project_file_records_how_the_book_was_built(book):
    project = json.loads(book.files["OEBPS/chess/project.json"])
    assert project["schema"] == 1
    assert project["template"] == "nic-classic"
    assert project["chapters"]["mode"] == "header"


def test_a_project_file_round_trips_into_a_spec(book):
    project = json.loads(book.files["OEBPS/chess/project.json"])
    restored = BookSpec.from_project(project)
    assert restored.title == "Test Book"
    assert restored.chapters.mode == "header"
    assert restored.auto_diagram_every == 6


def test_source_can_be_left_out_for_a_final_export():
    lean = build(all_games(), BookSpec(keep_source=False))
    assert not any(k.startswith("OEBPS/chess/") for k in lean.files)


def test_automatic_diagrams_do_not_displace_the_ones_the_pgn_asked_for():
    marked = games()  # this file has one {[#]} marker
    built = build(marked, BookSpec(auto_diagram_every=4))
    chapter = built.files["OEBPS/Text/chapter_001.xhtml"].decode("utf-8")
    assert chapter.count("cb-diagram") >= 1
    assert built.diagram_count >= 1


def test_fen_diagram_is_rendered_immediately_after_headers():
    game = read_pgn_file(str(CORPUS / "05_multiple_games.pgn")).games[0]
    game.start_fen = "8/8/4k3/8/8/8/4P3/4K3 w - - 0 1"
    game.start_diagram = True

    built = build([game], BookSpec(indexes=[]))
    chapter = built.files["OEBPS/Text/chapter_001.xhtml"].decode("utf-8")

    header_end = chapter.index("</header>")
    diagram_start = chapter.index('<figure class="cb-diagram"')
    moves_start = chapter.index('<div class="cb-moves">')
    assert header_end < diagram_start < moves_start


def test_side_to_move_marker_is_positioned_beside_the_board():
    built = build(games(), BookSpec(indexes=[]))
    css = built.files["OEBPS/Styles/chessbook.css"].decode("utf-8")
    assert ".cb-diagram-caption" in css
    assert "position: absolute" in css
    assert "right: -1.1em" in css
    assert "top: 50%" in css


def test_the_hybrid_keeps_the_svg_when_no_font_was_embedded():
    """The rule that hands the page to the font board needs a font to hand it to.

    `@supports` tests whether the engine parses a declaration; it cannot ask
    whether an `@font-face` loaded, and no CSS can. That is tolerable as a
    proxy for "a modern reader" — but only while a font was actually embedded.
    With embedding off, the book used to hide the SVG in favour of a board
    whose font it had never shipped, and the diagrams read `4t+vWlVmT5`.
    """
    from sigil_chess.layout.book import BookSpec, build

    built = build(
        games(),
        BookSpec(diagram_mode="font-with-svg-fallback", embed_font=False, indexes=[]),
    )
    css = built.files["OEBPS/Styles/chessbook.css"].decode("utf-8")

    assert "@font-face" not in css
    assert "@supports" not in css.replace("@supports rule", "")
    # The base half must survive, or both diagrams stack: nothing else in the
    # stylesheet gives .cb-svg-fallback a display at all.
    assert ".cb-svg-fallback" in css
    assert built.embedded_fonts == []
    assert any("fall back to SVG" in w for w in built.warnings)


def test_the_diagram_size_the_book_asks_for_reaches_the_page():
    """A width in the template CSS wins over the SVG's own dimensions.

    Nine templates each pinned their own millimetres, so choosing a diagram
    size changed a number inside the SVG and nothing a reader could see.
    """
    from sigil_chess.layout.book import BookSpec, build

    built = build(games(), BookSpec(diagram_size_mm=90.0, indexes=[]))
    css = built.files["OEBPS/Styles/chessbook.css"].decode("utf-8")
    assert ".cb-diagram img { width: 90mm; }" in css
    assert "width: 45mm" not in css


def test_diagrams_carry_a_side_to_move_marker(book):
    chapter = book.files["OEBPS/Text/chapter_001.xhtml"].decode("utf-8")
    if "cb-diagram" in chapter:
        assert "cb-stm-marker" in chapter
        assert 'data-stm="' in chapter


def test_the_side_to_move_marker_is_drawn_exactly_once(book):
    """The caption carries it; the SVG must not draw one as well.

    Both defaults were on, so every diagram in every SVG book showed the
    square twice — once beside the board and once under it. Nothing in the
    build could see it: the markup is valid, epubcheck passes, and the two
    markers live in different files. It took opening a book in a reader.

    The caption is the one that survives because it is the only one that can
    serve all three diagram modes: a font board is text, with no picture to
    put a marker inside.
    """
    import re

    svgs = [
        data.decode("utf-8")
        for name, data in book.files.items()
        if name.endswith(".svg")
    ]
    assert svgs, "this book was expected to carry SVG diagrams"
    for svg in svgs:
        box = re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', svg)
        assert box, "diagram has no viewBox"
        # The marker is drawn beside the board, and paying for it widens the
        # canvas. A square viewBox is the evidence that none was drawn --
        # cheaper to check than the rect, and it cannot be satisfied by a
        # marker that merely moved.
        assert box.group(1) == box.group(2), (
            f"viewBox {box.group(1)}x{box.group(2)} is not square, so the SVG "
            "reserved room for a side-to-move marker of its own"
        )

    chapter = book.files["OEBPS/Text/chapter_001.xhtml"].decode("utf-8")
    assert chapter.count("cb-stm-marker") == chapter.count('<figure class="cb-diagram"')


#: The whole class vocabulary, as chessbook/MARKUP.md freezes it.
#:
#: Written out rather than taken from one template's output. The reference used
#: to be whatever nic-classic emitted, which made the test stricter than the
#: contract it guards: MARKUP.md says in as many words that *adding* a class is
#: safe and only renaming or removing is not, and the test forbade both. A new
#: template that needed one legitimate extra class failed.
#:
#: Keeping the list here means adding a class costs an edit in two places -- the
#: contract and this list -- which is the deliberation the freeze is for, while
#: a typo in a class name still fails.
MARKUP_CONTRACT = frozenset({
    # Structure
    "cb-chapter", "cb-game", "cb-game-header", "cb-moves", "cb-result",
    # Header
    "cb-game-number", "cb-player", "cb-white", "cb-black", "cb-name", "cb-elo",
    "cb-event", "cb-event-name", "cb-site", "cb-round", "cb-date",
    "cb-opening", "cb-opening-name", "cb-eco", "cb-annotator",
    # Moves
    "cb-line", "cb-mainline", "cb-variation", "cb-movenum", "cb-move",
    "cb-piece", "cb-nag", "cb-comment",
    # Depth, one per level of variation
    "cb-depth-1", "cb-depth-2", "cb-depth-3", "cb-depth-4", "cb-depth-5",
    "cb-depth-6", "cb-depth-7", "cb-depth-8",
    # Diagrams
    "cb-diagram", "cb-diagram-caption", "cb-stm-marker", "cb-svg",
    "cb-svg-fallback", "cb-font-board", "cb-rank",
    # Indexes
    "cb-index", "cb-index-title", "cb-index-group", "cb-index-entry",
    "cb-ref", "cb-ref-white", "cb-ref-black",
    # A paragraph with the prose run into it rather than broken off. Set by the
    # designs that do that, so a stylesheet can tell a run-in comment (a span)
    # from a block one (a p) without guessing.
    "cb-run-in",
})


def test_every_template_stays_inside_the_markup_contract():
    # A template changes the stylesheet, and may fold deep variations, resize
    # diagrams or run the prose in -- but every class it emits is one the
    # contract in chessbook/MARKUP.md names. That is what lets a book be
    # restyled years later by somebody who has only that document.
    import re

    for identifier in available_templates():
        built = build(all_games(), BookSpec(template=identifier))
        chapter = built.files["OEBPS/Text/chapter_001.xhtml"].decode("utf-8")
        classes = set(re.findall(r"\bcb-[a-z0-9-]+", chapter))
        outside = classes - MARKUP_CONTRACT
        assert not outside, f"{identifier} emits {outside}, which MARKUP.md does not name"


def test_no_template_renames_what_another_one_uses():
    # The half of the freeze that matters most: two designs must mean the same
    # thing by the same name, or a stylesheet written for one silently
    # mis-styles the other.
    import re

    core = {"cb-game", "cb-game-header", "cb-moves", "cb-line", "cb-mainline",
            "cb-movenum", "cb-move", "cb-result"}
    for identifier in available_templates():
        built = build(all_games(), BookSpec(template=identifier))
        chapter = built.files["OEBPS/Text/chapter_001.xhtml"].decode("utf-8")
        classes = set(re.findall(r"\bcb-[a-z0-9-]+", chapter))
        assert core <= classes, f"{identifier} is missing {core - classes}"


def test_template_choice_changes_the_stylesheet():
    a = build(all_games(), BookSpec(template="nic-classic"))
    b = build(all_games(), BookSpec(template="informator"))
    assert a.files["OEBPS/Styles/chessbook.css"] != b.files["OEBPS/Styles/chessbook.css"]


def test_unknown_diagram_mode_is_refused():
    with pytest.raises(ValueError, match="unknown diagram mode"):
        build(all_games(), BookSpec(diagram_mode="holograms"))


def test_building_is_deterministic():
    first = build(all_games(), BookSpec(title="Same")).files
    second = build(all_games(), BookSpec(title="Same")).files
    assert first == second


def test_an_empty_book_still_builds():
    empty = build([], BookSpec(title="Nothing"))
    assert empty.game_count == 0
    ET.fromstring(empty.files["OEBPS/content.opf"])


# --------------------------------------------------------------------------
# ECO classification
# --------------------------------------------------------------------------


def test_every_eco_line_in_the_table_is_legal():
    # A wrong move sequence here would misclassify books silently, so the whole
    # table is replayed on import of the test suite.
    import chess

    from sigil_chess.core.eco import ECO_LINES

    for code, name, moves in ECO_LINES:
        board = chess.Board()
        for san in moves.split():
            try:
                board.push_san(san)
            except ValueError as exc:
                pytest.fail(f"{code} {name}: {san!r} is illegal ({exc})")


def test_eco_codes_are_unique():
    from sigil_chess.core.eco import ECO_LINES

    codes = [code for code, _, _ in ECO_LINES]
    assert len(codes) == len(set(codes))


def test_eco_table_covers_all_five_volumes():
    from sigil_chess.core.eco import ECO_LINES

    assert {code[0] for code, _, _ in ECO_LINES} == set("ABCDE")


def test_eco_table_is_complete():
    """All 500 codes, A00 to E99, with no gaps.

    A missing code is not harmless: a game whose opening falls in the gap gets
    its nearest ancestor instead, which is a plausible wrong answer rather than
    a visible absence.
    """
    from sigil_chess.core.eco import ECO_LINES

    present = {code for code, _, _ in ECO_LINES}
    expected = {f"{letter}{n:02d}" for letter in "ABCDE" for n in range(100)}
    assert present == expected, f"missing: {sorted(expected - present)}"


def test_every_eco_line_actually_reaches_its_own_code():
    """Replaying an entry must return that entry's code.

    Legality is not enough — a legal sequence filed under the wrong code
    misclassifies silently. This catches an entry whose position is shadowed by
    a deeper one, which is the failure mode of a generated table.
    """
    from sigil_chess.core.eco import ECO_LINES, classify_moves

    wrong = [
        (code, classify_moves(moves.split()).code)
        for code, _name, moves in ECO_LINES
        if classify_moves(moves.split()).code != code
    ]
    assert not wrong, f"{len(wrong)} entries classify as another code: {wrong[:5]}"


def test_eco_names_are_present_and_reasonable():
    from sigil_chess.core.eco import ECO_LINES

    for code, name, _moves in ECO_LINES:
        assert name.strip(), f"{code} has no name"
        assert not name.startswith(","), f"{code} has a malformed name: {name!r}"
        assert ",," not in name, f"{code} has a malformed name: {name!r}"


@pytest.mark.parametrize(
    ("moves", "expected"),
    [
        ("e4 c5 Nf3 d6 d4 cxd4 Nxd4 Nf6 Nc3 a6", "B90"),
        ("e4 e5 Nf3 Nc6 Bb5 Nf6 O-O Nxe4", "C67"),
        ("e4 e5 Nf3 Nc6 Bb5 a6 Ba4 Nf6 O-O Be7 Re1 b5 Bb3 O-O c3 d5", "C89"),
        ("d4 Nf6 c4 g6 Nc3 d5 cxd5 Nxd5", "D85"),
        ("d4 Nf6 c4 e6 Nc3 Bb4", "E20"),
        # A33 needs Nc3 on the board. Without it the line is A31 — the
        # hand-written table had this wrong, and this test encoded the error
        # until the table was generated from the source data.
        ("c4 c5 Nf3 Nf6 d4 cxd4 Nxd4 Nc6", "A31"),
        ("c4 e6 Nf3 Nf6 Nc3 c5 d4 cxd4 Nxd4 Nc6", "A33"),
        ("e4", "B00"),
        # Codes the 151-entry table never had.
        ("d4 f5 c4 Nf6 g3 g6 Bg2 Bg7 Nf3 O-O O-O d6", "A87"),
        ("e4 c6 d4 d5 Nc3 dxe4 Nxe4 Bf5", "B18"),
        ("e4 e6 d4 d5 Nc3 Bb4 e5 c5 a3 Bxc3+ bxc3 Ne7", "C18"),
        ("d4 d5 c4 c6 Nf3 Nf6 Nc3 dxc4 a4 Bf5", "D17"),
        ("d4 Nf6 c4 e6 Nf3 b6 g3 Ba6", "E15"),
    ],
)
def test_classification_of_known_lines(moves, expected):
    from sigil_chess.core.eco import classify_moves

    assert classify_moves(moves.split()).code == expected


def test_transposition_is_recognised():
    from sigil_chess.core.eco import classify_moves

    # A Nimzo-Indian reached through 1.Nf3 rather than 1.d4.
    direct = classify_moves(["d4", "Nf6", "c4", "e6", "Nc3", "Bb4", "Nf3"])
    transposed = classify_moves(["Nf3", "Nf6", "c4", "e6", "Nc3", "Bb4", "d4"])
    assert direct.code == transposed.code == "E21"


def test_the_deepest_matching_line_wins():
    from sigil_chess.core.eco import classify_moves

    shallow = classify_moves(["e4", "e5", "Nf3", "Nc6", "Bb5"])
    deep = classify_moves(["e4", "e5", "Nf3", "Nc6", "Bb5", "Nf6", "O-O", "Nxe4"])
    assert shallow.code == "C60"
    assert deep.code == "C67"
    assert deep.ply > shallow.ply


def test_an_unknown_opening_gets_no_code():
    from sigil_chess.core.eco import classify_moves

    assert not classify_moves(["a3", "h6", "a4", "h5"]).is_known


def test_illegal_moves_stop_the_walk_without_raising():
    from sigil_chess.core.eco import classify_moves

    # The opening is still classified even though the game goes wrong later.
    result = classify_moves(["e4", "e5", "Nf3", "Nc6", "Bb5", "Qz9", "Nf6"])
    assert result.code == "C60"


def test_a_game_from_a_set_up_position_is_never_classified():
    from sigil_chess.core.eco import classify_game

    study = games("04_from_position.pgn")[0]
    assert study.is_from_position
    assert not classify_game(study).is_known


def test_the_pgn_tag_is_preferred_over_derivation():
    from sigil_chess.core.eco import classify_game

    game = games("01_simple.pgn")[0]
    found = classify_game(game)
    assert found.code == "C67"
    assert found.from_header


def test_derivation_can_be_forced_over_the_tag():
    from sigil_chess.core.eco import classify_game

    game = games("01_simple.pgn")[0]
    game.eco = "A00"  # deliberately wrong
    found = classify_game(game, prefer_header=False)
    assert found.code == "C67"
    assert not found.from_header


def test_building_fills_in_missing_codes():
    corpus = games("05_multiple_games.pgn")
    assert all(g.eco is None for g in corpus)
    build(corpus, BookSpec(classify_eco="missing"))
    assert [g.eco for g in corpus] == ["C40", "D06", "A30"]


def test_classification_can_be_switched_off():
    corpus = games("05_multiple_games.pgn")
    build(corpus, BookSpec(classify_eco="never"))
    assert all(g.eco is None for g in corpus)


def test_unknown_eco_mode_is_refused():
    with pytest.raises(ValueError, match="unknown ECO mode"):
        build(games("05_multiple_games.pgn"), BookSpec(classify_eco="astrology"))


def test_eco_result_serializes():
    from sigil_chess.core.eco import classify_moves

    payload = classify_moves(["e4", "c5"]).to_dict()
    assert payload["code"] == "B20"
    assert payload["from_header"] is False


@pytest.mark.parametrize("settings", [{"titel": "x"}, {"chapters": {"mod": "count"}}])
def test_a_misspelt_setting_is_refused(settings):
    with pytest.raises(TypeError, match="unexpected keyword argument"):
        BookSpec.from_project(settings)
    reply = json.loads(build_book_json(json.dumps({"games": [], "spec": settings})))
    assert reply["ok"] is False
