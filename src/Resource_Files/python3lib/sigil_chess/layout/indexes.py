"""The indexes a chess book is expected to have.

Nobody wants to build these by hand, and a book without them is hard to use:
an index of players is how a reader finds the games they came for, and an index
of openings is how a repertoire book gets used as reference rather than read
front to back.

Conventions taken from published practice:

* players are listed ``Surname, Forename``, sorted with accents folded so that
  Löwenthal files under L;
* a player's games as White are set in roman, as Black in italic — the
  distinction lives in ``cb-ref-white`` / ``cb-ref-black``, not in the markup;
* openings group by ECO letter, since that is how a reader scans them.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from collections import defaultdict
from dataclasses import dataclass, field

import chess
import chess.polyglot

from sigil_chess.core.eco import classify_game, eco_letter_name
from sigil_chess.core.endgame import FAMILY_NAMES, classify_endgame
from sigil_chess.core.game import Game
from sigil_chess.core.players import PlayerName, PlayerRegistry, sort_key
from sigil_chess.core.themes import collect_themes, theme_name
from sigil_chess.layout.epub import xml_escape

__all__ = [
    "INDEX_KINDS",
    "IndexEntry",
    "build_endgames_index",
    "build_games_index",
    "build_index",
    "build_openings_index",
    "build_players_index",
    "build_positions_index",
    "build_themes_index",
]

INDEX_KINDS = ("players", "openings", "games", "endgames", "themes", "positions")


@dataclass
class IndexEntry:
    """One line of an index.

    An entry with no references and ``is_heading`` set is a group heading — the
    letter of an ECO volume, a family of endings — which is how a printed index
    breaks up a long alphabetical run.
    """

    label: str
    references: list[tuple[int, str]] = field(default_factory=list)
    sort_on: tuple = ()
    is_heading: bool = False
    #: ``data-*`` attributes carried on the entry. This is what makes an index
    #: machine-readable: a position entry carries its FEN and Zobrist key, so a
    #: reader application can search the book without reparsing it.
    data: dict[str, str] = field(default_factory=dict)

    def to_html(self, href_for) -> str:
        links = " ".join(
            f'<a class="cb-ref cb-ref-{role}" href="{xml_escape(href_for(number))}">'
            f"{number}</a>"
            for number, role in self.references
        )
        attributes = "".join(
            f' data-{name}="{xml_escape(value)}"'
            for name, value in sorted(self.data.items())
        )
        if self.is_heading:
            return (
                f'<p class="cb-index-entry cb-index-heading"{attributes}>'
                f'<span class="cb-index-name">{xml_escape(self.label)}</span></p>'
            )
        return (
            f'<p class="cb-index-entry"{attributes}>'
            f'<span class="cb-index-name">{xml_escape(self.label)}</span>'
            f'<span class="cb-index-refs">{links}</span></p>'
        )


def build_index(
    kind: str,
    games: list[Game],
    *,
    title: str = "",
    href_for=None,
    aliases: dict[str, list[str]] | None = None,
    derive_themes: bool = True,
    facts: list | None = None,
) -> str:
    """Build one index as an XHTML document.

    ``facts`` is an optional list of
    :class:`~sigil_chess.layout.cache.GameFacts`, parallel to *games*, holding
    the classifications the builder already worked out. Supplying it changes
    nothing about the output — only whether the work is done twice.
    """
    if kind not in INDEX_KINDS:
        raise ValueError(
            f"unknown index {kind!r}; expected one of {', '.join(INDEX_KINDS)}"
        )
    if facts is not None and len(facts) != len(games):
        raise ValueError("facts must be parallel to games")

    if kind == "players":
        entries = build_players_index(games, aliases=aliases)
    elif kind == "themes":
        entries = build_themes_index(games, derive=derive_themes, facts=facts)
    elif kind == "openings":
        entries = build_openings_index(games, facts=facts)
    elif kind == "endgames":
        entries = build_endgames_index(games, facts=facts)
    else:
        entries = {
            "games": build_games_index,
            "positions": build_positions_index,
        }[kind](games)
    heading = title or _DEFAULT_TITLES[kind]
    return _document(kind, heading, entries, href_for or _default_href)


def build_players_index(
    games: list[Game], *, aliases: dict[str, list[str]] | None = None
) -> list[IndexEntry]:
    """One entry per player, with the games they played and which colour."""
    registry = PlayerRegistry(aliases=dict(aliases or {}))
    for game in games:
        registry.add(game.white)
        registry.add(game.black)

    collected: dict[str, tuple[PlayerName, list[tuple[int, str]]]] = {}
    for number, game in enumerate(games, start=1):
        for raw, role in ((game.white, "white"), (game.black, "black")):
            name = registry.canonical(raw)
            if name is None:
                continue
            entry = collected.setdefault(name.key, (name, []))
            entry[1].append((number, role))

    entries = [
        IndexEntry(
            label=name.display,
            references=sorted(refs),
            sort_on=sort_key(name),
        )
        for name, refs in collected.values()
    ]
    return sorted(entries, key=lambda e: e.sort_on)


def _at(facts: list | None, position: int):
    """The precomputed facts for game *position*, or None to work them out."""
    return facts[position] if facts is not None else None


def build_openings_index(
    games: list[Game], *, facts: list | None = None
) -> list[IndexEntry]:
    """One entry per ECO code, grouped under the five ECO volumes.

    A reader scans this by letter, so each volume gets a heading. Games whose
    opening could not be classified are gathered at the end rather than
    dropped: a reader looking for a game must be able to find it even when the
    source file was careless and the position is outside the table.
    """
    grouped: dict[str, list[tuple[int, str]]] = defaultdict(list)
    names: dict[str, str] = {}

    for number, game in enumerate(games, start=1):
        known = _at(facts, number - 1)
        if known is not None:
            code, name = known.eco, known.opening_name
        else:
            found = classify_game(game)
            code = found.code if found.is_known else ""
            name = found.name
        key = code or "￿"  # sorts last
        grouped[key].append((number, "white"))
        if key not in names:
            label = game.opening_name or name
            if label:
                names[key] = label

    entries: list[IndexEntry] = []
    current_letter = ""
    for key in sorted(grouped):
        refs = sorted(grouped[key])
        if key == "￿":
            entries.append(
                IndexEntry(label="Unclassified", references=refs, sort_on=(key,))
            )
            continue

        letter = key[:1]
        if letter != current_letter:
            current_letter = letter
            heading = eco_letter_name(letter)
            entries.append(
                IndexEntry(
                    label=f"{letter} — {heading}" if heading else letter,
                    references=[],
                    sort_on=(key, ""),
                    is_heading=True,
                )
            )
        label = f"{key} {names[key]}" if key in names else key
        entries.append(IndexEntry(label=label, references=refs, sort_on=(key, "z")))
    return entries


def build_games_index(games: list[Game]) -> list[IndexEntry]:
    """Every game in book order: the table of contents of a games collection."""
    entries = []
    for number, game in enumerate(games, start=1):
        white = _label(game.white)
        black = _label(game.black)
        players = f"{white} — {black}" if white and black else (white or black or "Game")
        detail = " ".join(
            part
            for part in (_label(game.event), _year(game.date), game.result)
            if part
        )
        entries.append(
            IndexEntry(
                label=f"{players}   {detail}".strip(),
                references=[(number, "white")],
                sort_on=(number,),
            )
        )
    return entries


def build_endgames_index(
    games: list[Game], *, facts: list | None = None
) -> list[IndexEntry]:
    """One entry per material code, grouped by family of ending.

    A reader working on rook endings wants the games that reached one, so the
    families come first and the codes sit under them. Games that never
    simplified are collected under a final heading rather than omitted — an
    index that quietly drops half the book is worse than one that says so.
    """
    families: dict[str, dict[str, list[tuple[int, str]]]] = defaultdict(
        lambda: defaultdict(list)
    )
    detail: dict[str, dict[str, str]] = defaultdict(dict)
    unfinished: list[tuple[int, str]] = []

    for number, game in enumerate(games, start=1):
        known = _at(facts, number - 1)
        ending = known.endgame if known is not None else classify_endgame(game)
        if not ending.reached:
            unfinished.append((number, "white"))
            continue
        # The reference role stays "white": per MARKUP.md it means the colour
        # the player had, and reusing it for "the stronger side" would make
        # every index in the book mean two different things.
        families[ending.family][ending.code].append((number, "white"))
        if ending.opposite_bishops:
            detail[ending.family][ending.code] = "opposite-bishops"

    entries: list[IndexEntry] = []
    for order, family in enumerate(FAMILY_NAMES):
        codes = families.get(family)
        if not codes:
            continue
        entries.append(
            IndexEntry(
                label=FAMILY_NAMES[family],
                sort_on=(order, ""),
                is_heading=True,
                data={"family": family},
            )
        )
        for code in sorted(codes, key=_endgame_sort_key):
            note = detail[family].get(code)
            label = f"{code} (opposite-coloured bishops)" if note else code
            entries.append(
                IndexEntry(
                    label=label,
                    references=sorted(codes[code]),
                    sort_on=(order, code),
                    data={"family": family, "material": code},
                )
            )

    if unfinished:
        entries.append(
            IndexEntry(
                label="No endgame reached",
                references=sorted(unfinished),
                sort_on=(len(FAMILY_NAMES), ""),
                data={"family": "none"},
            )
        )
    return entries


def build_themes_index(
    games: list[Game], *, derive: bool = True, facts: list | None = None
) -> list[IndexEntry]:
    """One entry per theme, grouped by category.

    ``derive=False`` restricts the index to what a human marked — the setting
    for an author who has curated their own themes and does not want the
    machine adding to them.
    """
    grouped: dict[str, dict[str, list[tuple[int, str]]]] = defaultdict(
        lambda: defaultdict(list)
    )
    origins: dict[str, set[str]] = defaultdict(set)

    for number, game in enumerate(games, start=1):
        known = _at(facts, number - 1)
        if known is not None:
            tags = known.themes if derive else known.manual_themes
        else:
            tags = collect_themes(game, derive=derive)
        for tag in tags:
            grouped[tag.category][tag.theme].append((number, "white"))
            origins[tag.theme].add(tag.origin)

    entries: list[IndexEntry] = []
    for order, (category, heading) in enumerate(_THEME_CATEGORIES):
        themes = grouped.get(category)
        if not themes:
            continue
        entries.append(
            IndexEntry(
                label=heading,
                sort_on=(order, ""),
                is_heading=True,
                data={"category": category},
            )
        )
        for identifier in sorted(themes, key=lambda t: theme_name(t).lower()):
            entries.append(
                IndexEntry(
                    label=theme_name(identifier),
                    references=sorted(set(themes[identifier])),
                    sort_on=(order, theme_name(identifier).lower()),
                    data={
                        "theme": identifier,
                        "origin": ",".join(sorted(origins[identifier])),
                    },
                )
            )
    return entries


def build_positions_index(games: list[Game]) -> list[IndexEntry]:
    """Every position the book puts a diagram on, keyed by Zobrist hash.

    Indexing all positions would be useless in print and enormous in a file:
    a hundred games is eight thousand positions nobody will look up. The
    diagrams are the positions the book chose to show, which are the ones a
    reader can recognise and come looking for.

    Keying on Zobrist rather than on FEN is what makes the index worth having:
    the same position reached by two move orders in two different games
    collapses onto one entry, which is exactly the cross-reference a reader
    cannot build by hand.
    """
    collected: dict[int, tuple[str, list[tuple[int, str]]]] = {}
    for number, game in enumerate(games, start=1):
        shown = [move.fen_after for move, _request in game.find_diagrams()]
        if game.start_diagram:
            shown.append(game.start_fen)  # printed above the first move
        for fen in shown:
            if not fen:
                continue
            try:
                key = chess.polyglot.zobrist_hash(chess.Board(fen))
            except ValueError:
                continue  # a malformed FEN is reported by the parser, not here
            entry = collected.setdefault(key, (fen, []))
            entry[1].append((number, "white"))

    entries = []
    for key, (fen, refs) in collected.items():
        placement, stm = _position_label(fen)
        entries.append(
            IndexEntry(
                label=placement,
                references=sorted(set(refs)),
                sort_on=(placement, stm),
                data={
                    "fen": fen,
                    "zobrist": f"{key:016x}",
                    "stm": stm,
                },
            )
        )
    return sorted(entries, key=lambda e: e.sort_on)


def _position_label(fen: str) -> tuple[str, str]:
    """The piece placement and side to move, which is how a position is looked up."""
    parts = (fen or "").split(" ")
    placement = parts[0] if parts else ""
    stm = parts[1] if len(parts) > 1 else "w"
    return placement, stm


#: Material codes sort by the stronger side's forces, heaviest first, so a
#: family's entries run Q, R, B, N, P rather than alphabetically.
_MATERIAL_ORDER = {"Q": 0, "R": 1, "B": 2, "N": 3, "P": 4, "K": 5}


def _endgame_sort_key(code: str) -> tuple:
    head = code.split(" vs ", 1)[0]
    ranked = []
    for part in head.split("+"):
        count = "".join(c for c in part if c.isdigit())
        letter = "".join(c for c in part if c.isalpha())[:1]
        ranked.append((_MATERIAL_ORDER.get(letter, 9), -int(count or 1)))
    return (ranked, code)


_THEME_CATEGORIES = (
    ("tactical", "Tactical themes"),
    ("strategic", "Strategic themes"),
    ("endgame", "Endgame themes"),
    ("form", "Form and circumstance"),
)


# --------------------------------------------------------------------------
# Document
# --------------------------------------------------------------------------

_DEFAULT_TITLES = {
    "players": "Index of Players",
    "openings": "Index of Openings",
    "games": "Index of Games",
    "endgames": "Index of Endgames",
    "themes": "Index of Themes",
    "positions": "Index of Positions",
}


def _document(kind: str, title: str, entries: list[IndexEntry], href_for) -> str:
    body = "\n".join(entry.to_html(href_for) for entry in entries)
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        "<!DOCTYPE html>\n"
        '<html xmlns="http://www.w3.org/1999/xhtml" '
        'xmlns:epub="http://www.idpf.org/2007/ops">\n'
        "<head>\n"
        f"  <title>{xml_escape(title)}</title>\n"
        '  <meta charset="utf-8"/>\n'
        '  <link rel="stylesheet" type="text/css" href="../Styles/chessbook.css"/>\n'
        "</head>\n"
        "<body>\n"
        f'<nav class="cb-index cb-index-{kind}" epub:type="index">\n'
        f'<h1 class="cb-index-title">{xml_escape(title)}</h1>\n'
        f"{body}\n"
        "</nav>\n"
        "</body>\n"
        "</html>\n"
    )


def _default_href(number: int) -> str:
    return f"../Text/game_{number:04d}.xhtml#game-{number:03d}"


def _label(value: str) -> str:
    cleaned = (value or "").strip()
    return "" if cleaned in ("", "?", "-") else cleaned


def _year(pgn_date: str) -> str:
    head = (pgn_date or "").split(".")[0]
    return head if head.isdigit() else ""
