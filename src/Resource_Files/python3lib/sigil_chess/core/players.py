"""Making one player out of six spellings.

The same person arrives in a PGN as ``Carlsen, Magnus``, ``Carlsen, M.``,
``M. Carlsen``, ``CARLSEN Magnus`` and ``Carlsen,Magnus``. An index that lists
all five is worse than no index, so names are normalised to a canonical
``Surname, Forename`` and grouped by a key that ignores the differences that do
not matter.

The one thing this deliberately does *not* do is guess across initials. ``Polgar,
J.`` and ``Polgar, Judit`` merge, because an initial is consistent with the full
name; ``Polgar, Judit`` and ``Polgar, Zsuzsa`` never do, nor do ``Polgar,
Sofia`` and ``Polgar, Susan``. A bare ``Polgar, S.`` in a book that has both is
left as its own entry, because it could be either. The outcome does not depend
on the order the spellings arrived in. Where a book needs a
merge the algorithm will not make, the project file carries explicit aliases.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from typing import Any

from sigil_chess._core import call

__all__ = ["PlayerName", "PlayerRegistry", "normalise_name", "sort_key"]


@dataclass(frozen=True)
class PlayerName:
    """A parsed player name."""

    surname: str
    forenames: tuple[str, ...] = ()
    raw: str = ""

    @property
    def display(self) -> str:
        """``Surname, Forename`` — how a chess book's index prints it."""
        if not self.forenames:
            return self.surname
        return f"{self.surname}, {' '.join(self.forenames)}"

    @property
    def key(self) -> str:
        """Identity of a canonical name: surname and forenames, folded.

        On the names a :class:`PlayerRegistry` returns, equal keys mean the
        same person.
        """
        return call("core.player_key", {"name": asdict(self)})

    @property
    def is_known(self) -> bool:
        return bool(self.surname)

    def is_compatible_with(self, other: PlayerName) -> bool:
        """True when the two spellings could be the same person.

        An initial matches a full forename; two different full forenames do not
        match each other, however similar.
        """
        return call("core.players_compatible", {"name": asdict(self), "other": asdict(other)})


def normalise_name(raw: str) -> PlayerName:
    """Parse a name in any of the spellings PGN files use."""
    return _name(call("core.normalise_name", {"text": raw or ""}))


def sort_key(name: PlayerName) -> tuple[str, str]:
    """Sort key for an index: by surname, then forenames, accents folded."""
    surname, forenames = call("core.player_sort_key", {"name": asdict(name)})
    return surname, forenames


@dataclass
class PlayerRegistry:
    """Collects the spellings in a book and decides which are one person."""

    aliases: dict[str, list[str]] = field(default_factory=dict)
    #: Every spelling registered, in order and once each.
    _added: dict[str, None] = field(default_factory=dict, init=False)

    def add(self, raw: str) -> PlayerName | None:
        """Register a spelling and return the canonical name for it so far."""
        self._added[raw or ""] = None
        return self.canonical(raw)

    def canonical(self, raw: str) -> PlayerName | None:
        found = self._ask(raw=raw or "")
        return _name(found) if found else None

    def all_names(self) -> list[PlayerName]:
        return [_name(data) for data in self._ask()]

    def _ask(self, **question: str) -> Any:
        return call(
            "core.registry", {"aliases": self.aliases, "added": list(self._added), **question}
        )


def _name(data: dict[str, Any]) -> PlayerName:
    return PlayerName(data["surname"], tuple(data["forenames"]), data["raw"])
