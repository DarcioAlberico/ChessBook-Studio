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
        """Identity of a canonical name: surname and forenames, folded.

        On the names a :class:`PlayerRegistry` returns, equal keys mean the
        same person.
        """
        return f"{_fold(self.surname)}|{_fold(' '.join(self.forenames))}"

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
        elif _is_initial(words[-1]) and not _is_initial(words[0]):
            # "Kasparov G", "Van Wely L" -- surname first, initials trailing.
            start = len(words) - 1
            while start > 1 and _is_initial(words[start - 1]):
                start -= 1
            surname = " ".join(words[:start])
            forenames = words[start:]
        elif words[0].isupper() and not _is_initial(words[0]) and not words[-1].isupper():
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
    #: Folded spelling -> the name it parsed to, or was declared to be.
    _seen: dict[str, PlayerName] = field(default_factory=dict, init=False)
    #: Surname plus first initial -> the distinct names found there.
    _groups: dict[str, dict[str, PlayerName]] = field(default_factory=dict, init=False)
    #: The same, resolved: name key -> the person's canonical name.
    _resolved: dict[str, dict[str, PlayerName]] = field(default_factory=dict, init=False)
    _declared: set[str] = field(default_factory=set, init=False)

    def __post_init__(self) -> None:
        # Explicit aliases win over anything the algorithm would decide.
        for canonical, spellings in self.aliases.items():
            parsed = normalise_name(canonical)
            self._declared.add(parsed.key)
            self._file(parsed)
            for spelling in [canonical, *spellings]:
                self._seen[_fold(spelling)] = parsed

    def add(self, raw: str) -> PlayerName | None:
        """Register a spelling and return the canonical name for it so far."""
        if _fold(raw) not in self._seen:
            parsed = normalise_name(raw)
            if not parsed.is_known:
                return None
            self._seen[_fold(raw)] = parsed
            self._file(parsed)
        return self.canonical(raw)

    def canonical(self, raw: str) -> PlayerName | None:
        parsed = self._seen.get(_fold(raw))
        if parsed is None:
            return None
        return self._resolve(_group(parsed))[parsed.key]

    def all_names(self) -> list[PlayerName]:
        people = {
            person.key: person
            for group in self._groups
            for person in self._resolve(group).values()
        }
        return sorted(people.values(), key=sort_key)

    def _file(self, name: PlayerName) -> None:
        group = _group(name)
        self._groups.setdefault(group, {}).setdefault(name.key, name)
        self._resolved.pop(group, None)

    def _resolve(self, group: str) -> dict[str, PlayerName]:
        """Decide who is who among the names sharing a surname and initial.

        The fullest spellings are placed first, so "Carlsen, Magnus" is what
        "Carlsen, M." merges into. A spelling compatible with two different
        people is not guessed: it stays a person of its own.
        """
        if group not in self._resolved:
            people: list[PlayerName] = []
            resolved: dict[str, PlayerName] = {}
            for key, name in sorted(
                self._groups[group].items(),
                key=lambda item: (
                    item[0] not in self._declared,
                    [-n for n in _specificity(item[1])],
                    item[0],
                ),
            ):
                matches = [p for p in people if name.is_compatible_with(p)]
                if len(matches) != 1 or key in self._declared:
                    matches = [name]
                    people.append(name)
                resolved[key] = matches[0]
            self._resolved[group] = resolved
        return self._resolved[group]


# --------------------------------------------------------------------------
# Helpers
# --------------------------------------------------------------------------


def _fold(text: str) -> str:
    """Lower-case and strip accents, for comparison only."""
    decomposed = unicodedata.normalize("NFKD", text or "")
    return "".join(c for c in decomposed if not unicodedata.combining(c)).lower().strip()


def _group(name: PlayerName) -> str:
    """Only names that share this can be the same person."""
    initial = _fold(name.forenames[0])[:1] if name.forenames else ""
    return f"{_fold(name.surname)}|{initial}"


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
    words = text.replace(",", " , ").split()
    # A word alone before the comma is a surname, even one spelled like a
    # title: "Im, Dongwon".
    kept = [
        word
        for index, word in enumerate(words)
        if (index == 0 and words[1:2] == [","]) or _fold(word).rstrip(".") not in _TITLES
    ]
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
