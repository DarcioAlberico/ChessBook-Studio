"""The chess validator.

Every test here builds markup that is valid XHTML and would pass epubcheck.
That is the point: these are the defects that survive every other check in the
pipeline and reach the reader.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import json

import chess
import pytest

from sigil_chess.bridge import validate_book_json
from sigil_chess.validate import ERROR, INFO, WARNING, validate_book


def fen_after(*sans: str) -> str:
    board = chess.Board()
    for san in sans:
        board.push_san(san)
    return board.fen()


def move(san: str, *sans: str) -> str:
    """One `cb-move` span carrying the position the move produces."""
    return (
        f'<span class="cb-move" data-uci="" data-fen="{fen_after(*sans)}">{san}</span>'
    )


def line(*spans: str) -> str:
    return '<p class="cb-line cb-mainline">' + "".join(spans) + "</p>"


def document(body: str, bookpath: str = "OEBPS/Text/chapter_001.xhtml") -> dict:
    return {
        "bookpath": bookpath,
        "text": (
            '<?xml version="1.0" encoding="utf-8"?>\n'
            '<html xmlns="http://www.w3.org/1999/xhtml">\n<body>\n'
            f"{body}\n</body>\n</html>\n"
        ),
    }


def severities(report, severity):
    return [i for i in report.issues if i.severity == severity]


# --------------------------------------------------------------------------
# A correct book has nothing to say
# --------------------------------------------------------------------------


GOOD_LINE = line(
    move("e4", "e4"),
    move("e5", "e4", "e5"),
    move("Nf3", "e4", "e5", "Nf3"),
    move("Nc6", "e4", "e5", "Nf3", "Nc6"),
)


def test_a_correct_line_produces_no_issues():
    report = validate_book([document(GOOD_LINE)])
    assert report.issues == []


def test_figurine_moves_are_read_as_moves():
    # ♘f3 is Nf3. A validator that could not read the book's own notation
    # would report every piece move in every figurine template as illegal.
    body = line(
        move("e4", "e4"),
        move("e5", "e4", "e5"),
        move('<span class="cb-piece" data-piece="N">♘</span>f3', "e4", "e5", "Nf3"),
    )
    assert validate_book([document(body)]).issues == []


def test_annotation_symbols_on_a_move_are_not_part_of_the_move():
    body = line(
        move("e4", "e4"),
        move("e5!?", "e4", "e5"),
        move("Nf3+", "e4", "e5", "Nf3"),
    )
    assert validate_book([document(body)]).issues == []


# --------------------------------------------------------------------------
# Errors: the book states something false
# --------------------------------------------------------------------------


def test_an_illegal_move_is_an_error():
    body = line(
        move("e4", "e4"),
        # Qh5 is legal here, but the span says Qh8 -- which is not.
        f'<span class="cb-move" data-fen="{fen_after("e4", "e5")}">Qh8</span>',
    )
    errors = severities(validate_book([document(body)]), ERROR)
    assert len(errors) == 1
    assert "cannot be played" in errors[0].message


def test_a_data_fen_that_will_not_parse_is_an_error():
    body = line(
        move("e4", "e4"),
        '<span class="cb-move" data-fen="this is not a position">e5</span>',
    )
    errors = severities(validate_book([document(body)]), ERROR)
    assert len(errors) == 1
    assert "will not parse" in errors[0].message


def test_a_move_whose_data_fen_is_the_wrong_position_is_an_error():
    # The move says e5 and the position says the move was e6. Valid XHTML,
    # legal chess, and the book is wrong.
    body = line(
        move("e4", "e4"),
        f'<span class="cb-move" data-fen="{fen_after("e4", "e6")}">e5</span>',
    )
    errors = severities(validate_book([document(body)]), ERROR)
    assert len(errors) == 1
    assert "not the position this move produces" in errors[0].message


def test_the_first_move_of_a_line_is_not_checked_against_the_line_above():
    # A variation continues from before the bracket. Checking its first move
    # against the last move of the main line would report correct analysis as
    # illegal, which is the failure that makes a validator get switched off.
    body = (
        line(move("e4", "e4"), move("e5", "e4", "e5"), move("Nf3", "e4", "e5", "Nf3"))
        + '<p class="cb-line cb-variation cb-depth-1">'
        + move("Bc4", "e4", "e5", "Bc4")
        + move("Bc5", "e4", "e5", "Bc4", "Bc5")
        + "</p>"
    )
    assert validate_book([document(body)]).issues == []


# --------------------------------------------------------------------------
# Diagrams
# --------------------------------------------------------------------------


def diagram(fen: str, src: str = "../Images/dg_a.svg", alt: str = "Chess diagram") -> str:
    return (
        f'<figure class="cb-diagram" data-fen="{fen}" data-mode="svg">'
        f'<img class="cb-svg" src="{src}" alt="{alt}"/></figure>'
    )


IMAGES = ["OEBPS/Images/dg_a.svg", "OEBPS/Images/dg_b.svg"]


def test_a_diagram_matching_the_move_above_it_is_fine():
    body = GOOD_LINE + diagram(fen_after("e4", "e5", "Nf3", "Nc6"))
    assert validate_book([document(body)], files=IMAGES).issues == []


def test_a_diagram_showing_a_different_position_is_an_error():
    body = GOOD_LINE + diagram(fen_after("e4", "e5", "Nf3", "Nf6"))
    errors = severities(validate_book([document(body)], files=IMAGES), ERROR)
    assert len(errors) == 1
    assert "does not show the position of the move above it" in errors[0].message


def test_a_diagram_differing_only_in_the_clocks_is_not_an_error():
    # The move counters are not visible in a diagram. Reporting them would be
    # reporting a difference nobody can see.
    fen = fen_after("e4", "e5", "Nf3", "Nc6")
    placement, rest = fen.split(" ", 1)
    fields = rest.split(" ")
    fields[-2], fields[-1] = "9", "9"
    body = GOOD_LINE + diagram(placement + " " + " ".join(fields))
    assert severities(validate_book([document(body)], files=IMAGES), ERROR) == []


def test_a_diagram_pointing_at_a_missing_file_is_an_error():
    body = GOOD_LINE + diagram(
        fen_after("e4", "e5", "Nf3", "Nc6"), src="../Images/nowhere.svg"
    )
    errors = severities(validate_book([document(body)], files=IMAGES), ERROR)
    assert len(errors) == 1
    assert "not found in the book" in errors[0].message


def test_a_diagram_with_no_alt_text_is_an_accessibility_warning():
    body = GOOD_LINE + diagram(fen_after("e4", "e5", "Nf3", "Nc6"), alt="")
    warnings = severities(validate_book([document(body)], files=IMAGES), WARNING)
    assert len(warnings) == 1
    assert "no alt text" in warnings[0].message


def test_the_same_position_in_two_files_is_reported_as_info():
    fen = fen_after("e4", "e5", "Nf3", "Nc6")
    body = GOOD_LINE + diagram(fen, src="../Images/dg_a.svg") + diagram(
        fen, src="../Images/dg_b.svg"
    )
    infos = severities(validate_book([document(body)], files=IMAGES), INFO)
    assert len(infos) == 1
    assert "separate" in infos[0].message


# --------------------------------------------------------------------------
# Headers that contradict the moves
# --------------------------------------------------------------------------


def game(result_attr: str, printed: str, eco_attr: str = "", eco: str = "") -> str:
    header = ""
    if eco:
        header = f'<header class="cb-game-header"><p class="cb-opening">'\
                 f'<span class="cb-eco">{eco}</span></p></header>'
    eco_data = f' data-eco="{eco_attr}"' if eco_attr else ""
    return (
        f'<section class="cb-game" data-result="{result_attr}"{eco_data}>'
        f"{header}"
        f'<div class="cb-moves">{GOOD_LINE}</div>'
        f'<p class="cb-result">{printed}</p>'
        f"</section>"
    )


def test_a_header_result_matching_the_printed_one_is_fine():
    assert severities(validate_book([document(game("1-0", "1-0"))]), WARNING) == []


def test_a_half_point_written_with_symbols_still_matches():
    assert severities(
        validate_book([document(game("1/2-1/2", "½-½"))]), WARNING
    ) == []


def test_a_header_result_contradicting_the_printed_one_is_a_warning():
    warnings = severities(validate_book([document(game("1-0", "0-1"))]), WARNING)
    assert len(warnings) == 1
    assert "marked 1-0" in warnings[0].message


def test_a_declared_eco_contradicting_the_printed_one_is_a_warning():
    warnings = severities(
        validate_book([document(game("1-0", "1-0", eco_attr="C67", eco="B90"))]),
        WARNING,
    )
    assert len(warnings) == 1
    assert "C67" in warnings[0].message and "B90" in warnings[0].message


def test_an_abbreviated_player_name_is_a_warning():
    body = (
        '<section class="cb-game" data-result="*">'
        '<header class="cb-game-header">'
        '<p class="cb-player"><span class="cb-name">Carlsen, M.</span></p>'
        "</header></section>"
    )
    warnings = severities(validate_book([document(body)]), WARNING)
    assert len(warnings) == 1
    assert "abbreviated" in warnings[0].message


# --------------------------------------------------------------------------
# The book as a whole
# --------------------------------------------------------------------------


def test_the_same_game_twice_is_reported_as_info():
    one = document(game("1-0", "1-0"), "OEBPS/Text/chapter_001.xhtml")
    two = document(game("1-0", "1-0"), "OEBPS/Text/chapter_002.xhtml")
    infos = severities(validate_book([one, two]), INFO)
    assert len(infos) == 1
    assert "also appears" in infos[0].message


def test_mixed_notation_languages_are_a_warning():
    # Nf3 is English, Cf3 is Portuguese for the same move. A book with both
    # was assembled from two sources.
    english = document(GOOD_LINE, "OEBPS/Text/chapter_001.xhtml")
    board = chess.Board()
    for san in ("e4", "e5"):
        board.push_san(san)
    portuguese = document(
        line(
            move("e4", "e4"),
            move("e5", "e4", "e5"),
            f'<span class="cb-move" data-fen="{fen_after("e4", "e5", "Nf3")}">Cf3</span>',
        ),
        "OEBPS/Text/chapter_002.xhtml",
    )
    warnings = severities(validate_book([english, portuguese]), WARNING)
    assert any("more than one language" in w.message for w in warnings)


def test_one_language_throughout_is_not_a_warning():
    report = validate_book([document(GOOD_LINE)])
    assert not any("more than one language" in i.message for i in report.issues)


# --------------------------------------------------------------------------
# Fonts
# --------------------------------------------------------------------------


CHESS_CSS = {
    "bookpath": "OEBPS/Styles/chessbook.css",
    "text": (
        "@font-face { font-family: 'Chess Merida'; "
        "src: url('../Fonts/merida.ttf'); }\n"
        ".cb-font-board { font-family: 'Chess Merida', monospace; }\n"
    ),
}


def test_an_embedded_and_licensed_font_is_fine():
    report = validate_book(
        [document(GOOD_LINE)],
        files=["OEBPS/Fonts/merida.ttf"],
        stylesheets=[CHESS_CSS],
        declared_licences=["Chess Merida"],
    )
    assert report.issues == []


def test_an_embedded_font_with_no_declared_licence_is_a_warning():
    report = validate_book(
        [document(GOOD_LINE)],
        files=["OEBPS/Fonts/merida.ttf"],
        stylesheets=[CHESS_CSS],
    )
    warnings = severities(report, WARNING)
    assert len(warnings) == 1
    assert "no recorded licence" in warnings[0].message


def _line(*moves: str) -> str:
    return '<p class="cb-line cb-mainline">' + "".join(moves) + "</p>"


def _move(body: str, uci: str, fen: str) -> str:
    return f'<span class="cb-move" data-uci="{uci}" data-fen="{fen}">{body}</span>'


AFTER_E4 = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"
AFTER_E5 = "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2"
AFTER_NF3 = "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2"


@pytest.mark.parametrize(
    "label, head",
    [
        ("unicode", '<span class="cb-piece" data-piece="N">♘</span>'),
        ("font-en", '<span class="cb-piece" data-piece="N">N</span>'),
        ("font-pt", '<span class="cb-piece" data-piece="N">C</span>'),
        ("plain-pt", ""),
    ],
)
def test_a_piece_move_is_read_however_the_book_spells_it(label, head):
    """The validator has to read a move it did not write.

    It used to reconstruct the English SAN by swapping Unicode figurines back
    to letters, which works for exactly one of these four books. In the other
    three every piece move came back illegal -- hundreds of false errors in a
    Portuguese book or an Informator-styled one, which is how an author learns
    to switch the validator off and stop seeing the true ones.
    """
    text = head + "f3" if head else "Cf3"
    report = validate_book(
        [document(
            _line(_move("e4", "e2e4", AFTER_E4), _move("e5", "e7e5", AFTER_E5),
                  _move(text, "g1f3", AFTER_NF3))
        )]
    )
    assert severities(report, ERROR) == [], f"{label}: {report.issues}"


def test_a_promotion_does_not_have_its_own_piece_read_as_the_mover():
    """``a8=Q`` carries a piece span, and it is not the piece that moved.

    The move is a pawn's. Taking the first `cb-piece` in the span would
    rewrite it as ``Q8=Q`` and report a legal promotion as illegal -- which is
    what happens if the search is not anchored to the head of the move.
    """
    before = "8/P7/8/8/8/8/8/K6k w - - 0 1"
    after = "Q7/8/8/8/8/8/8/K6k b - - 0 1"
    body = 'a8=<span class="cb-piece" data-piece="Q">♕</span>'
    report = validate_book(
        [document(
            _line(_move("Ka1", "a1a1", before)) + _line(_move(body, "a7a8q", after))
        )]
    )
    assert not any("cannot be played" in i.message for i in report.issues)


FIGURINE_CSS = {
    "bookpath": "OEBPS/Styles/chessbook.css",
    "text": (
        "@font-face { font-family: 'Chess Merida Figurine'; "
        "src: url('../Fonts/merida-figurine.ttf'); }\n"
        ".cb-piece { font-family: 'Chess Merida Figurine'; }\n"
    ),
}


def test_a_figurine_subset_owes_the_same_licence_as_the_font_it_came_from():
    """The Informator look embeds the chess font under a derived family name.

    It is the same typeface inside the same book, so the same permission is
    needed to ship it — and a check that matched the family literally let it
    through without a word.
    """
    report = validate_book(
        [document(GOOD_LINE)],
        files=["OEBPS/Fonts/merida-figurine.ttf"],
        stylesheets=[FIGURINE_CSS],
    )
    warnings = severities(report, WARNING)
    assert len(warnings) == 1
    assert "no recorded licence" in warnings[0].message


def test_declaring_the_base_font_covers_its_figurine_subset():
    report = validate_book(
        [document(GOOD_LINE)],
        files=["OEBPS/Fonts/merida-figurine.ttf"],
        stylesheets=[FIGURINE_CSS],
        declared_licences=["Chess Merida"],
    )
    assert severities(report, WARNING) == []


def test_a_text_font_is_not_dragged_into_the_chess_licence_check():
    """"Alpha" and "Motif" are ordinary words as well as chess fonts.

    Stripping only the one suffix this program appends, rather than matching
    any family that contains a listed name, is what keeps a book's text font
    out of it.
    """
    report = validate_book(
        [document(GOOD_LINE)],
        files=["OEBPS/Fonts/alphasans.ttf"],
        stylesheets=[{
            "bookpath": "OEBPS/Styles/chessbook.css",
            "text": (
                "@font-face { font-family: 'Alpha Sans'; "
                "src: url('../Fonts/alphasans.ttf'); }\n"
            ),
        }],
    )
    assert severities(report, WARNING) == []


def test_an_embedded_font_whose_file_is_missing_is_an_error():
    report = validate_book(
        [document(GOOD_LINE)],
        files=[],
        stylesheets=[CHESS_CSS],
        declared_licences=["Chess Merida"],
    )
    errors = severities(report, ERROR)
    assert len(errors) == 1
    assert "does not carry" in errors[0].message


def test_a_chess_font_used_but_never_embedded_is_an_error():
    sheet = {
        "bookpath": "OEBPS/Styles/chessbook.css",
        "text": ".cb-font-board { font-family: 'Chess Merida', monospace; }\n",
    }
    errors = severities(
        validate_book([document(GOOD_LINE)], stylesheets=[sheet]), ERROR
    )
    assert len(errors) == 1
    assert "not embedded" in errors[0].message


# --------------------------------------------------------------------------
# Reporting
# --------------------------------------------------------------------------


def test_issues_carry_the_line_they_are_on():
    body = "\n".join([
        line(move("e4", "e4")),
        '<p class="cb-line cb-mainline">'
        '<span class="cb-move" data-fen="not a position">e5</span></p>',
    ])
    errors = severities(validate_book([document(body)]), ERROR)
    assert len(errors) == 1
    # Two lines of XML preamble, then the body tag, then our two lines.
    assert errors[0].line == 5


def test_errors_are_reported_before_warnings():
    body = (
        line(
            move("e4", "e4"),
            f'<span class="cb-move" data-fen="{fen_after("e4", "e6")}">e5</span>',
        )
        + diagram(fen_after("e4", "e6"), alt="")
    )
    report = validate_book([document(body)], files=IMAGES)
    assert report.issues[0].severity == ERROR
    assert report.error_count >= 1 and report.warning_count >= 1


def test_counts_add_up():
    report = validate_book([document(GOOD_LINE)])
    assert report.error_count == report.warning_count == report.info_count == 0


# --------------------------------------------------------------------------
# The bridge
# --------------------------------------------------------------------------


def test_bridge_returns_the_same_answer_as_the_domain():
    body = line(
        move("e4", "e4"),
        f'<span class="cb-move" data-fen="{fen_after("e4", "e6")}">e5</span>',
    )
    request = {"documents": [document(body)]}
    reply = json.loads(validate_book_json(json.dumps(request)))
    assert reply["ok"] is True
    assert reply["error_count"] == 1
    assert reply["issues"][0]["severity"] == ERROR


def test_bridge_on_an_empty_book_says_nothing_is_wrong():
    reply = json.loads(validate_book_json("{}"))
    assert reply["ok"] is True
    assert reply["issues"] == []


def test_bridge_reports_bad_input_as_data_not_an_exception():
    reply = json.loads(validate_book_json("{not json}"))
    assert reply["ok"] is False
    assert reply["error"]
