"""The book inventory behind the Reports dialog.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import json

import chess

from sigil_chess.bridge import book_report_json
from sigil_chess.report import build_report


def fen_after(*sans: str) -> str:
    board = chess.Board()
    for san in sans:
        board.push_san(san)
    return board.fen()


def move(san: str, *sans: str) -> str:
    return f'<span class="cb-move" data-fen="{fen_after(*sans)}">{san}</span>'


LINE = '<p class="cb-line cb-mainline">' + "".join([
    move("e4", "e4"),
    move("e5", "e4", "e5"),
    move("Nf3", "e4", "e5", "Nf3"),
    move("Nc6", "e4", "e5", "Nf3", "Nc6"),
]) + '<span class="cb-nag" data-nag="5">⁉</span></p>'


def game(white="Carlsen, Magnus", black="Caruana, Fabiano",
         result="1-0", eco="C67", event="Sinquefield Cup",
         extra="") -> str:
    return (
        f'<section class="cb-game" data-result="{result}" data-eco="{eco}">'
        f'<header class="cb-game-header">'
        f'<p class="cb-player cb-white"><span class="cb-name">{white}</span></p>'
        f'<p class="cb-player cb-black"><span class="cb-name">{black}</span></p>'
        f'<p class="cb-event"><span class="cb-event-name">{event}</span></p>'
        f'</header>'
        f'<div class="cb-moves">{LINE}</div>{extra}'
        f'</section>'
    )


def diagram(fen: str, src: str) -> str:
    return (
        f'<figure class="cb-diagram" data-fen="{fen}" data-mode="svg">'
        f'<img class="cb-svg" src="{src}" alt="Chess diagram"/></figure>'
    )


def document(body: str, bookpath="OEBPS/Text/chapter_001.xhtml") -> dict:
    return {"bookpath": bookpath, "text": f"<html><body>{body}</body></html>"}


FILES = [
    {"bookpath": "OEBPS/Images/dg_a.svg", "bytes": 5_200},
    {"bookpath": "OEBPS/Images/dg_b.svg", "bytes": 4_100},
    {"bookpath": "OEBPS/Fonts/merida.ttf", "bytes": 61_000},
]

CSS = [{
    "bookpath": "OEBPS/Styles/chessbook.css",
    "text": ("@font-face { font-family: 'Chess Merida'; "
             "src: url('../Fonts/merida.ttf'); }\n"
             ".cb-font-board { font-family: 'Chess Merida', monospace; }\n"),
}]


# --------------------------------------------------------------------------
# Games
# --------------------------------------------------------------------------


def test_a_game_is_reported_with_its_header_and_its_counts():
    report = build_report([document(game())])
    assert len(report.games) == 1

    row = report.games[0]
    assert row.number == 1
    assert row.white == "Carlsen, Magnus"
    assert row.black == "Caruana, Fabiano"
    assert row.result == "1-0"
    assert row.eco == "C67"
    assert row.event == "Sinquefield Cup"
    # Four plies is a two-move game, which is how every book counts.
    assert row.moves == 2


def test_games_are_numbered_across_the_whole_book_not_per_chapter():
    one = document(game(white="A"), "OEBPS/Text/chapter_001.xhtml")
    two = document(game(white="B") + game(white="C"),
                   "OEBPS/Text/chapter_002.xhtml")
    numbers = [row.number for row in build_report([one, two]).games]
    assert numbers == [1, 2, 3]


def test_a_games_diagrams_are_counted_against_that_game():
    body = game(extra=diagram(fen_after("e4", "e5"), "../Images/dg_a.svg"))
    assert build_report([document(body)], files=FILES).games[0].diagrams == 1


# --------------------------------------------------------------------------
# Diagrams
# --------------------------------------------------------------------------


def test_a_diagram_carries_its_file_and_its_size():
    body = game(extra=diagram(fen_after("e4"), "../Images/dg_a.svg"))
    rows = build_report([document(body)], files=FILES).diagrams
    assert len(rows) == 1
    assert rows[0].href == "OEBPS/Images/dg_a.svg"
    assert rows[0].bytes == 5_200
    assert rows[0].uses == 1


def test_the_same_position_used_twice_is_one_file_counted_once():
    # A diagram repeated in three chapters is one file. Adding its size up
    # three times would make the book look three times its real weight.
    fen = fen_after("e4")
    one = document(diagram(fen, "../Images/dg_a.svg"),
                   "OEBPS/Text/chapter_001.xhtml")
    two = document(diagram(fen, "../Images/dg_a.svg"),
                   "OEBPS/Text/chapter_002.xhtml")
    report = build_report([one, two], files=FILES)

    assert len(report.diagrams) == 1
    assert report.diagrams[0].uses == 2
    assert len(report.diagrams[0].used_in) == 2
    assert report.total_diagram_bytes == 5_200


def test_diagrams_are_listed_biggest_first():
    body = (diagram(fen_after("e4"), "../Images/dg_b.svg")
            + diagram(fen_after("d4"), "../Images/dg_a.svg"))
    rows = build_report([document(body)], files=FILES).diagrams
    assert [row.bytes for row in rows] == [5_200, 4_100]


def test_a_diagram_whose_file_is_missing_reports_no_size_rather_than_failing():
    body = diagram(fen_after("e4"), "../Images/nowhere.svg")
    rows = build_report([document(body)], files=FILES).diagrams
    assert rows[0].bytes == 0


# --------------------------------------------------------------------------
# Notation
# --------------------------------------------------------------------------


def test_nags_are_counted_with_their_symbol_and_code():
    report = build_report([document(game()), document(game(), "OEBPS/Text/c2.xhtml")])
    assert report.notation == [{"symbol": "⁉", "nag": 5, "count": 2}]


def test_the_notation_language_is_reported_when_it_is_unambiguous():
    # N is only English, so a book of Nf3 is an English book.
    assert build_report([document(LINE)]).notation_languages == ["en"]


def test_a_book_mixing_languages_reports_none():
    english = document(LINE, "OEBPS/Text/c1.xhtml")
    portuguese = document(
        '<p class="cb-line cb-mainline">'
        + move("e4", "e4") + move("e5", "e4", "e5")
        + f'<span class="cb-move" data-fen="{fen_after("e4", "e5", "Nf3")}">Cf3</span>'
        + "</p>",
        "OEBPS/Text/c2.xhtml",
    )
    assert build_report([english, portuguese]).notation_languages == []


# --------------------------------------------------------------------------
# Fonts
# --------------------------------------------------------------------------


def test_an_embedded_font_is_reported_with_its_file_and_weight():
    report = build_report([document(LINE)], files=FILES, stylesheets=CSS)
    merida = [f for f in report.fonts if f["family"] == "Chess Merida"]
    assert len(merida) == 1
    assert merida[0]["embedded"] is True
    assert merida[0]["used"] is True
    assert merida[0]["bytes"] == 61_000


def test_a_font_used_but_not_embedded_is_reported_as_such():
    sheet = [{
        "bookpath": "OEBPS/Styles/chessbook.css",
        "text": ".cb-font-board { font-family: 'Chess Alpha'; }\n",
    }]
    report = build_report([document(LINE)], files=FILES, stylesheets=sheet)
    alpha = next(f for f in report.fonts if f["family"] == "Chess Alpha")
    assert alpha["embedded"] is False
    assert alpha["used"] is True


# --------------------------------------------------------------------------
# The bridge
# --------------------------------------------------------------------------


def test_bridge_returns_the_same_answer_as_the_domain():
    request = {
        "documents": [document(game(extra=diagram(fen_after("e4"),
                                                  "../Images/dg_a.svg")))],
        "files": FILES,
        "stylesheets": CSS,
    }
    reply = json.loads(book_report_json(json.dumps(request)))
    assert reply["ok"] is True
    assert len(reply["games"]) == 1
    assert reply["games"][0]["white"] == "Carlsen, Magnus"
    assert reply["diagrams"][0]["bytes"] == 5_200
    assert reply["total_diagram_bytes"] == 5_200


def test_bridge_on_an_empty_book_reports_nothing_rather_than_failing():
    reply = json.loads(book_report_json("{}"))
    assert reply["ok"] is True
    assert reply["games"] == []
    assert reply["diagrams"] == []


def test_bridge_reports_bad_input_as_data():
    reply = json.loads(book_report_json("{not json}"))
    assert reply["ok"] is False
    assert reply["error"]
