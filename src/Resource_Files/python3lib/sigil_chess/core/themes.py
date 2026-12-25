"""Themes: what a game is *about*.

An index of themes is the one index a reader uses to study rather than to look
something up. The spec asks for it to be driven by the author's own marking —
a ``Theme`` tag on the game, a ``{[%theme sacrifice]}`` marker on a move, or the
NAG the annotator already wrote — and that is the primary source here.

On top of that there is a second, strictly optional source: themes the position
*proves*. A game that ends in ``#`` ended in mate; a SAN of ``b8=N`` is an
underpromotion; a check delivered by a piece other than the one that moved is
discovered. None of these needs an engine or a judgement call, so deriving them
adds real entries to the index without inventing anything.

What is deliberately **not** derived is anything requiring evaluation.
"Sacrifice" is the obvious temptation and the obvious trap: material given up
and returned six moves later is a combination, material given up and lost is a
blunder, and telling them apart needs an engine or an annotator. So a sacrifice
enters the index only when a human said so — through a marker, or through the
compensation NAGs ($44–$47) an annotator writes for exactly this.

Every tag records its ``origin``, so a book can index only what the author
marked, and a reader can tell the difference.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass

from sigil_chess._core import call
from sigil_chess.core.game import Game

__all__ = [
    "THEMES",
    "THEME_TAGS",
    "Theme",
    "ThemeTag",
    "collect_themes",
    "theme_name",
]


#: PGN tags read as a comma or semicolon separated list of themes.
THEME_TAGS = ("Theme", "Themes", "ChessBookThemes")


#: A game of this many moves or fewer, decisively won, is a miniature — the
#: traditional chapter of short brilliancies.
MINIATURE_MOVES = 25


TACTICAL = "tactical"


STRATEGIC = "strategic"


ENDGAME = "endgame"


FORM = "form"


@dataclass(frozen=True)
class Theme:
    """One entry of the theme catalogue."""

    identifier: str
    name: str
    category: str = TACTICAL


@dataclass(frozen=True)
class ThemeTag:
    """One theme found in one game."""

    theme: str
    #: ``manual`` (a tag or marker the author wrote), ``nag`` (an annotation
    #: symbol), or ``derived`` (proved by the position).
    origin: str = "manual"
    #: Where in the game, or 0 for a theme attached to the whole game.
    ply: int = 0

    @property
    def name(self) -> str:
        return theme_name(self.theme)

    @property
    def category(self) -> str:
        entry = THEMES.get(self.theme)
        return entry.category if entry else TACTICAL

    @property
    def move_number(self) -> int:
        return (self.ply + 1) // 2

    def to_dict(self) -> dict:
        return {"theme": self.theme, "origin": self.origin, "ply": self.ply}

    @classmethod
    def from_dict(cls, data: dict) -> ThemeTag:
        return cls(
            theme=data.get("theme", ""),
            origin=data.get("origin", "manual"),
            ply=int(data.get("ply", 0)),
        )


def theme_name(identifier: str) -> str:
    """The display name of a theme, catalogued or not."""
    return call("core.theme_name", {"text": identifier})


def normalize(raw: str) -> str:
    """Fold an author's spelling onto a catalogue identifier.

    ``Back Rank Mate``, ``back_rank_mate`` and ``back-rank-mate`` are the same
    theme; anything unrecognised keeps its own slug rather than being discarded.
    """
    return call("core.normalize_theme", {"text": raw or ""})


def collect_themes(game: Game, *, derive: bool = True) -> list[ThemeTag]:
    """Every theme of *game*, deduplicated and in a stable order.

    Set ``derive=False`` to index only what a human marked, which is what an
    author who has curated their own themes will want.
    """
    return [ThemeTag(**tag) for tag in call("core.collect_themes", {"game": game, "derive": derive})]


#: The themes with a canonical name. Anything else an author writes is kept
#: verbatim rather than dropped -- a book about a theme this table never heard of
#: must still be able to index it.
THEMES: dict[str, Theme] = {row[0]: Theme(*row) for row in call("core.themes")}
