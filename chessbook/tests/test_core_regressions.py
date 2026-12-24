"""Regression tests for defects found by review of the chess core."""

from __future__ import annotations

import pytest

from sigil_chess.core import edit
from sigil_chess.core.caret import resolve_caret
from sigil_chess.core.eco import classify_game
from sigil_chess.core.fen import validate_fen
from sigil_chess.core.game import DiagramRequest, Game
from sigil_chess.core.pgn import game_to_pgn, parse_pgn_text, read_pgn_bytes
from sigil_chess.core.players import PlayerRegistry, normalise_name
from sigil_chess.core.san import detect_language, translate_san
from sigil_chess.core.themes import collect_themes
from sigil_chess.layout.book import BookSpec, build
from sigil_chess.layout.indexes import build_players_index, build_positions_index


def game_from(pgn: str) -> Game:
    report = parse_pgn_text(pgn)
    assert report.games, "test PGN produced no games"
    return report.games[0]


def movetext(game: Game) -> str:
    return game_to_pgn(game).split("\n\n", 1)[1]


# -- encoding ----------------------------------------------------------------


@pytest.mark.parametrize(
    "name",
    [
        "Hübner, Müller, Döry",
        "São João, ação e situações de Raúl",
        "É à côté, été: ½-½ nº 1",
    ],
)
def test_western_cp1252_is_not_read_as_cyrillic(name):
    report = read_pgn_bytes(f'[White "{name}"]\n\n1. e4 *\n'.encode("cp1252"))
    assert report.encoding == "cp1252"
    assert report.games[0].white == name


@pytest.mark.parametrize("name", ["Юсупов", "Иванов", "Ли, Ян"])
def test_short_russian_headers_are_cp1251(name):
    report = read_pgn_bytes(f'[White "{name}"]\n\n1. e4 *\n'.encode("cp1251"))
    assert report.encoding == "cp1251"
    assert report.games[0].white == name


def test_a_byte_cp1251_leaves_undefined_does_not_crash():
    report = read_pgn_bytes(b'[White "a"]\n\n1. e4 {x \x98 y} *\n')
    assert report.encoding == "cp1252"
    assert len(report.games) == 1


# -- caret -------------------------------------------------------------------


@pytest.mark.parametrize(
    "text",
    [
        "1.e4 e5 2.Nf3",
        "1. e4! e5?! 2. Nf3!?",
        "1. e4$1 e5$14 2. Nf3",
        "1.e4 1...e5 2.Nf3",
        "1. e4 ... e5 2. Nf3",
    ],
)
def test_caret_replays_common_notation(text):
    position = resolve_caret(text, len(text))
    assert (position.ply, position.san, position.unread_token) == (3, "Nf3", "")


# -- players -----------------------------------------------------------------


@pytest.mark.parametrize(
    "names",
    [
        ["Polgar, S.", "Polgar, Sofia", "Polgar, Susan"],
        ["Polgar, Susan", "Polgar, Sofia", "Polgar, S."],
    ],
)
def test_same_initial_different_forenames_stay_apart(names):
    registry = PlayerRegistry()
    for name in names:
        registry.add(name)
    found = {name: registry.canonical(name) for name in names}
    assert {name: player.display for name, player in found.items()} == {n: n for n in names}
    assert len({player.key for player in found.values()}) == 3


def test_players_index_keeps_the_polgar_sisters_apart():
    games = [Game(headers={"White": n}) for n in ("Polgar, Sofia", "Polgar, Susan")]
    assert [e.label for e in build_players_index(games)] == ["Polgar, Sofia", "Polgar, Susan"]


def test_an_unambiguous_initial_still_merges():
    games = [Game(headers={"White": n}) for n in ("Polgar, S.", "Polgar, Susan")]
    assert [(e.label, len(e.references)) for e in build_players_index(games)] == [
        ("Polgar, Susan", 2)
    ]


@pytest.mark.parametrize(
    ("raw", "display"),
    [
        ("Kasparov G", "Kasparov, G."),
        ("Carlsen M.", "Carlsen, M."),
        ("Van Wely L", "Van Wely, L."),
        ("M. Carlsen", "Carlsen, M."),
        ("Im, Dongwon", "Im, Dongwon"),
        ("GM Carlsen, Magnus", "Carlsen, Magnus"),
    ],
)
def test_name_spellings(raw, display):
    assert normalise_name(raw).display == display


# -- PGN writing -------------------------------------------------------------


def test_braces_in_a_comment_survive_writing():
    game = game_from("1. e4 e5 2. Nf3 *")
    edit.set_comment(game, [0], "set {x} done")
    assert game_from(game_to_pgn(game)).moves[0].comment_after == "set (x) done"


def test_markers_before_the_first_move_and_a_variation_round_trip():
    game = game_from(
        "{[%cal Ge2e4][%theme pin] intro} 1. e4 ({[%csl Rd4][#] alt} 1. d4) e5 *"
    )
    again = game_from(game_to_pgn(game))
    assert again.annotations.arrows == ["Ge2e4"]
    head = again.moves[0].variations[0][0]
    assert head.annotations_before.highlights == ["Rd4"]
    assert head.diagram_before is True
    assert head.comment_before == "alt"
    assert game_to_pgn(again) == game_to_pgn(game)
    assert Game.from_dict(game.to_dict()).to_dict() == game.to_dict()
    assert "pin" in {tag.theme for tag in collect_themes(again)}


def test_empty_markers_add_no_keys():
    payload = game_from("1. e4 (1. d4) e5 *").to_dict()
    assert "annotations" not in payload
    head = payload["moves"][0]["variations"][0][0]
    assert not {"annotations_before", "diagram_before"} & head.keys()


def test_automatic_diagrams_are_not_written_as_author_requests():
    game = game_from("1. e4 e5 2. Nf3 Nc6 *")
    game.moves[1].diagram = DiagramRequest(origin="auto")
    game.moves[2].diagram = DiagramRequest(origin="manual")
    again = game_from(game_to_pgn(game))
    assert [m.diagram is not None for m in again.moves] == [False, False, True, False]


def test_rebuilding_stored_source_without_spacing_has_no_diagrams():
    games = [game_from("1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 *")]
    first = build(games, BookSpec(auto_diagram_every=2))
    assert first.diagram_count == 4
    stored = [game_from(game_to_pgn(g)) for g in games]
    assert build(stored, BookSpec(auto_diagram_every=0)).diagram_count == 0


# -- editing -----------------------------------------------------------------


def test_editing_a_short_fen_game_keeps_move_colours():
    game = game_from(
        '[SetUp "1"]\n[FEN "4k3/4p3/8/8/8/8/4P3/4K3 b - -"]\n\n1... e5 2. e4 Ke7 *'
    )
    edit.delete_from(game, [2])
    assert [m.ply for m in game.moves] == [2, 3]


def test_cutting_a_whole_variation_leaves_no_empty_one():
    game = game_from("1. e4 e5 (1... c5) 2. Nf3 *")
    result = edit.delete_from(game, [1, 0, 0])
    assert result.ok and result.path == [1]
    assert game.moves[1].variations == []
    assert "(" not in movetext(game)


# -- notation ----------------------------------------------------------------


@pytest.mark.parametrize(
    ("tokens", "language"),
    [(["Cxe5", "Dxd4", "Txf1+"], "pt"), (["Sxe5", "Lxf7+"], "de"), (["Фхd5", "Лхe1"], "ru")],
)
def test_captures_count_towards_language_detection(tokens, language):
    assert detect_language(tokens) == language


@pytest.mark.parametrize(
    ("san", "expected"), [("Nf3!?", "Cf3!?"), ("e4!", "e4!"), ("O-O??", "O-O??")]
)
def test_translation_keeps_the_annotation(san, expected):
    assert translate_san(san, target="pt") == expected


# -- classification ----------------------------------------------------------


@pytest.mark.parametrize("tag", ["?", "", "-"])
def test_a_placeholder_eco_header_is_ignored(tag):
    found = classify_game(game_from(f'[ECO "{tag}"]\n\n1. e4 c5 *'))
    assert (found.code[:1], found.from_header) == ("B", False)


def test_non_ascii_theme_names_are_kept():
    game = game_from('[Theme "Sacrifício; Peão passado; Жертва"]\n\n1. e4 *')
    assert {tag.theme for tag in collect_themes(game)} == {
        "sacrifício",
        "peão-passado",
        "жертва",
    }


@pytest.mark.parametrize(
    ("fen", "move"),
    [("5k2/8/8/8/8/8/8/4K2R w K - 0 1", "O-O+"), ("3k4/8/8/8/8/8/8/R3K3 w Q - 0 1", "O-O-O+")],
)
def test_a_castling_check_is_not_discovered(fen, move):
    game = game_from(f'[SetUp "1"]\n[FEN "{fen}"]\n\n1. {move} *')
    assert [t.theme for t in collect_themes(game)] == []


@pytest.mark.parametrize(
    "fen",
    [
        "4k3/4p3/8/4p3/8/8/8/4K3 w - e6 0 2",  # origin still occupied
        "4k3/8/4n3/4p3/8/8/8/4K3 w - e6 0 2",  # square itself occupied
    ],
)
def test_an_occupied_en_passant_path_is_an_error(fen):
    assert "en_passant.occupied" in {i.code for i in validate_fen(fen).errors}


# -- indexes -----------------------------------------------------------------


def test_the_positions_index_includes_set_up_diagrams():
    game = game_from('[SetUp "1"]\n[FEN "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"]\n\n1. e4 *')
    assert [e.data["fen"] for e in build_positions_index([game])] == [game.start_fen]


@pytest.mark.parametrize(
    ("movetext", "lossless"),
    [
        ("1. e4 {fine} e5 $1 (1... c5) 2. Nf3", True),
        ("1. e4 e5 2. Ke3 {lost} Nc6", False),
        ("1. e4 e5 2. Zz9 Nf3", False),
    ],
)
def test_a_report_says_whether_the_source_can_be_rewritten_from_it(movetext, lossless):
    report = parse_pgn_text(f'[White "A"]\n[Black "B"]\n[Result "*"]\n\n{movetext} *\n')
    assert report.to_dict()["lossless"] is lossless


@pytest.mark.parametrize("raw", ["GM", ",", " ", "N.N."])
def test_a_title_alone_is_nobody(raw):
    assert not normalise_name(raw).is_known
    assert PlayerRegistry().add(raw) is None


@pytest.mark.parametrize(
    ("raw", "display"),
    [
        ("Magnus Oen Carlsen", "Carlsen, Magnus Oen"),
        ("Byrne R E", "Byrne, R. E."),
        ("VAN Foreest", "Van, Foreest"),
        # All shouted says nothing about the order, so it is read as western.
        ("CARLSEN MAGNUS OEN", "Oen, Carlsen Magnus"),
    ],
)
def test_names_of_several_words(raw, display):
    assert normalise_name(raw).display == display


def test_a_declared_name_wins_over_a_fuller_spelling():
    registry = PlayerRegistry(aliases={"Fischer, B.": ["Bobby"]})
    registry.add("Fischer, Bernhard James")
    registry.add("Fischer, B")
    assert registry.canonical("Fischer, B").display == "Fischer, B."
    assert registry.canonical("Bobby").display == "Fischer, B."


def test_two_initials_that_differ_are_two_people():
    registry = PlayerRegistry()
    for name in ("Byrne, Robert E.", "Byrne, Robert D."):
        registry.add(name)
    assert len(registry.all_names()) == 2


def test_cyrillic_initials_are_initials():
    assert normalise_name("Каспаров Г.").display == "Каспаров, Г."
    registry = PlayerRegistry()
    for name in ("Каспаров, Г.", "Каспаров, Гарри"):
        registry.add(name)
    assert [name.display for name in registry.all_names()] == ["Каспаров, Гарри"]


@pytest.mark.parametrize(
    "movetext",
    [
        "1. e4 e5 2. Nf3 Qz9",  # the last move
        "1. e4 e5 2. Zz9 Qq8 3. Nf3",  # two in a row
        "1. e4 e5 2. Nf3 Zz9 Qz9",  # both
    ],
)
def test_a_lost_move_is_noticed_wherever_it_stands(movetext):
    report = parse_pgn_text(f"{movetext} *\n")
    assert report.to_dict()["lossless"] is False
    assert "pgn.unparsed_token" in {issue.code for issue in report.issues}
