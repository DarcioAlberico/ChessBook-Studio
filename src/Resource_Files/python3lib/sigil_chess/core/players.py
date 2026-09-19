"""Making one player out of six spellings.

The same person arrives in a PGN as ``Carlsen, Magnus``, ``Carlsen, M.``,
``M. Carlsen``, ``CARLSEN Magnus`` and ``Carlsen,Magnus``. An index that lists
all five is worse than no index, so names are normalised to a canonical
``Surname, Forename`` and grouped by a key that ignores the differences that do
not matter.

The one thing this deliberately does *not* do is guess across initials. ``Polgar,
J.`` and ``Polgar, Judit`` merge, because an initial is consistent with the full
name; ``Polgar, Judit`` and ``Polgar, Zsuzsa`` never do. Where a book needs a
merge the algorithm will not make, the project file carries explicit aliases.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import re
import unicodedata
from dataclasses import dataclass, field

__all__ = ["PlayerName", "PlayerRegistry", "normalise_name", "sort_key"]

_PLACEHOLDERS = {"", "?", "-", "n.n.", "nn", "unknown"}
_SPACE_RE = re.compile(r"\s+")
_INITIAL_RE = re.compile(r"^([A-Za-zÀ-ÿ])\.?$")

#: Suffixes and titles that are not part of a name.
_TITLES = {"gm", "im", "fm", "wgm", "wim", "wfm", "cm", "wcm", "nm", "dr"}
_SUFFIXES = {"jr", "jr.", "sr", "sr.", "ii", "iii", "iv"}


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
        """A grouping key: surname plus first-forename initial, folded."""
        initial = _fold(self.forenames[0])[:1] if self.forenames else ""
        return f"{_fold(self.surname)}|{initial}"

    @property
    def is_known(self) -> bool:
        return bool(self.surname)

    def is_compatible_with(self, other: PlayerName) -> bool:
        """True when the two spellings could be the same person.

        An initial matches a full forename; two different full forenames do not
        match each other, however similar.
        """
        if _fold(self.surname) != _fold(other.surname):
            return False
        for mine, theirs in zip(self.forenames, other.forenames, strict=False):
            if _is_initial(mine) or _is_initial(theirs):
                if _fold(mine)[:1] != _fold(theirs)[:1]:
                    return False
            elif _fold(mine) != _fold(theirs):
                return False
        return True


def normalise_name(raw: str) -> PlayerName:
    """Parse a name in any of the spellings PGN files use."""
    text = _SPACE_RE.sub(" ", (raw or "").strip())
    if text.lower() in _PLACEHOLDERS:
        return PlayerName(surname="", raw=raw or "")

    text = _strip_titles(text)

    if "," in text:
        surname, _, rest = text.partition(",")
        forenames = rest.split()
    else:
        words = text.split()
        if len(words) == 1:
            surname, forenames = words[0], []
        elif words[0].isupper() and not words[-1].isupper():
            # "CARLSEN Magnus" -- the shouted word is the surname.
            surname, forenames = words[0], words[1:]
        else:
            # "Magnus Carlsen" -- western order, surname last.
            surname, forenames = words[-1], words[:-1]

    return PlayerName(
        surname=_titlecase(surname.strip()),
        forenames=tuple(_titlecase(part) for part in forenames if part),
        raw=raw or "",
    )


def sort_key(name: PlayerName) -> tuple[str, str]:
    """Sort key for an index: by surname, then forenames, accents folded."""
    return (_fold(name.surname), _fold(" ".join(name.forenames)))


@dataclass
class PlayerRegistry:
    """Collects the spellings in a book and decides which are one person."""

    aliases: dict[str, list[str]] = field(default_factory=dict)
    _canonical: dict[str, PlayerName] = field(default_factory=dict, init=False)
    _seen: dict[str, str] = field(default_factory=dict, init=False)

    def __post_init__(self) -> None:
        # Explicit aliases win over anything the algorithm would decide.
        for canonical, spellings in self.aliases.items():
            parsed = normalise_name(canonical)
            self._canonical[parsed.key] = parsed
            for spelling in [canonical, *spellings]:
                self._seen[_fold(spelling)] = parsed.key

    def add(self, raw: str) -> PlayerName | None:
        """Register a spelling and return the canonical name for it."""
        forced = self._seen.get(_fold(raw))
        if forced:
            return self._canonical[forced]

        parsed = normalise_name(raw)
        if not parsed.is_known:
            return None

        existing = self._canonical.get(parsed.key)
        if existing is None or (
            parsed.is_compatible_with(existing)
            and _specificity(parsed) > _specificity(existing)
        ):
            # Prefer the fullest spelling seen: "Carlsen, Magnus" over
            # "Carlsen, M.". Counting forenames is not enough -- both of those
            # have exactly one.
            self._canonical[parsed.key] = parsed
        self._seen[_fold(raw)] = parsed.key
        return self._canonical[parsed.key]

    def canonical(self, raw: str) -> PlayerName | None:
        key = self._seen.get(_fold(raw))
        return self._canonical.get(key) if key else None

    def all_names(self) -> list[PlayerName]:
        return sorted(self._canonical.values(), key=sort_key)

    @property
    def spelling_count(self) -> int:
        return len(self._seen)


# --------------------------------------------------------------------------
# Helpers
# --------------------------------------------------------------------------


def _fold(text: str) -> str:
    """Lower-case and strip accents, for comparison only."""
    decomposed = unicodedata.normalize("NFKD", text or "")
    return "".join(c for c in decomposed if not unicodedata.combining(c)).lower().strip()


def _is_initial(word: str) -> bool:
    return bool(_INITIAL_RE.match(word or ""))


def _specificity(name: PlayerName) -> tuple[int, int]:
    """How much a spelling actually tells us.

    Written-out forenames first, then total length. "Carlsen, Magnus" beats
    "Carlsen, M." even though both carry exactly one forename.
    """
    spelled_out = sum(1 for part in name.forenames if not _is_initial(part))
    return spelled_out, len(" ".join(name.forenames))


def _strip_titles(text: str) -> str:
    words = [w for w in text.replace(",", " , ").split() if w]
    kept = [w for w in words if _fold(w).rstrip(".") not in _TITLES]
    rebuilt = " ".join(kept).replace(" , ", ", ").strip()
    return rebuilt.strip(",").strip()


def _titlecase(word: str) -> str:
    """Case a name part without destroying the ones that carry meaning.

    ``McDonald`` and ``van der Wiel`` must survive; ``CARLSEN`` should not stay
    shouted. A word that is already mixed-case is left exactly as written,
    because whoever typed it knew something.
    """
    if not word:
        return word
    if _is_initial(word):
        return word.upper().rstrip(".") + "."
    if word.isupper() or word.islower():
        return word.capitalize()
    return word
