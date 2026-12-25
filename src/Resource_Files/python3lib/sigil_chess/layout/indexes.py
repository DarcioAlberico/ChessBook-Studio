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

from dataclasses import asdict, dataclass, field

from sigil_chess._core import call
from sigil_chess.core.game import Game

INDEX_KINDS = tuple(call("layout.constants")["index_kinds"])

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
        hrefs = _hrefs(href_for, (number for number, _ in self.references))
        return call("layout.index_entry_html", {"entry": asdict(self), "hrefs": hrefs})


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
    return call(
        "layout.build_index",
        {
            "kind": kind,
            "games": games,
            "title": title,
            "hrefs": _hrefs(href_for, range(1, len(games) + 1)),
            "aliases": aliases or {},
            "derive_themes": derive_themes,
            "facts": facts,
        },
    )


def build_players_index(
    games: list[Game], *, aliases: dict[str, list[str]] | None = None
) -> list[IndexEntry]:
    """One entry per player, with the games they played and which colour."""
    return _entries("players", games, aliases=aliases or {})


def build_openings_index(
    games: list[Game], *, facts: list | None = None
) -> list[IndexEntry]:
    """One entry per ECO code, grouped under the five ECO volumes.

    A reader scans this by letter, so each volume gets a heading. Games whose
    opening could not be classified are gathered at the end rather than
    dropped: a reader looking for a game must be able to find it even when the
    source file was careless and the position is outside the table.
    """
    return _entries("openings", games, facts=facts)


def build_games_index(games: list[Game]) -> list[IndexEntry]:
    """Every game in book order: the table of contents of a games collection."""
    return _entries("games", games)


def build_endgames_index(
    games: list[Game], *, facts: list | None = None
) -> list[IndexEntry]:
    """One entry per material code, grouped by family of ending.

    A reader working on rook endings wants the games that reached one, so the
    families come first and the codes sit under them. Games that never
    simplified are collected under a final heading rather than omitted — an
    index that quietly drops half the book is worse than one that says so.
    """
    return _entries("endgames", games, facts=facts)


def build_themes_index(
    games: list[Game], *, derive: bool = True, facts: list | None = None
) -> list[IndexEntry]:
    """One entry per theme, grouped by category.

    ``derive=False`` restricts the index to what a human marked — the setting
    for an author who has curated their own themes and does not want the
    machine adding to them.
    """
    return _entries("themes", games, derive_themes=derive, facts=facts)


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
    return _entries("positions", games)


def _hrefs(href_for, numbers) -> dict[str, str]:
    """What *href_for* answers for each number; without it the core has its own."""
    return {str(number): href_for(number) for number in numbers} if href_for else {}


def _entries(kind: str, games: list[Game], **arguments) -> list[IndexEntry]:
    entries = call("layout.index_entries", {"kind": kind, "games": games, **arguments})
    for entry in entries:
        entry["references"] = [(number, role) for number, role in entry["references"]]
        entry["sort_on"] = tuple(entry["sort_on"])
    return [IndexEntry(**entry) for entry in entries]
