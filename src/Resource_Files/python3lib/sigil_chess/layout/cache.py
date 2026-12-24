"""Incremental rebuild.

The spec asks for a full build of a hundred games in under thirty seconds and
a rebuild after editing one game in under two. Those are different problems: the
first is about being fast, the second is about not doing the work at all.

So each game's finished XHTML and the diagrams it produced are stored under a
key made of the game's own content plus every option that could change its
output. Change one move and that game's key changes and it alone is typeset
again; change the diagram size and every key changes, because every game's
output really did change.

**What is not cached** is anything cross-game: chapter grouping, the indexes,
the stylesheet, the EPUB container. Those are cheap — a book's indexes are a
scan of already-parsed models — and caching them would mean invalidating on
edits to *other* games, which is where incremental build systems go wrong.

The cache is a plain JSON file the caller owns. It lives outside the book: a
stale cache costs a slow build, never a wrong one, because a key that does not
match is simply a miss.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import hashlib
import json
import os
from dataclasses import dataclass, field

from sigil_chess.core.eco import classify_game
from sigil_chess.core.endgame import EndgameResult, classify_endgame
from sigil_chess.core.game import Game
from sigil_chess.core.themes import ThemeTag, collect_themes

__all__ = [
    "CACHE_VERSION",
    "BuildCache",
    "CacheEntry",
    "GameFacts",
    "game_digest",
]

#: Bumped whenever a change to the renderers would make stored output wrong.
#: Every existing entry misses after a bump, which is the intended behaviour:
#: a cache that survives a renderer change serves yesterday's diagrams.
CACHE_VERSION = 1


@dataclass
class GameFacts:
    """What the indexes need to know about one game.

    Every one of these costs a replay or a board scan, and every one is a pure
    function of the game — which makes them exactly the wrong thing to compute
    again on a rebuild where the game did not change. Without this the indexes
    dominate an incremental build: on a thousand-game book they were two thirds
    of the time, all of it spent rediscovering what the previous build knew.
    """

    eco: str = ""
    opening_name: str = ""
    endgame: EndgameResult = field(default_factory=EndgameResult)
    themes: list[ThemeTag] = field(default_factory=list)
    #: Themes are collected twice — with and without derivation — because the
    #: two produce different indexes and which one a book wants is a setting.
    manual_themes: list[ThemeTag] = field(default_factory=list)

    @classmethod
    def derive(cls, game: Game) -> GameFacts:
        found = classify_game(game)
        return cls(
            eco=found.code if found.is_known else "",
            opening_name=(game.opening_name or found.name or ""),
            endgame=classify_endgame(game),
            themes=collect_themes(game, derive=True),
            manual_themes=collect_themes(game, derive=False),
        )

    def to_dict(self) -> dict:
        return {
            "eco": self.eco,
            "opening_name": self.opening_name,
            "endgame": self.endgame.to_dict(),
            "themes": [t.to_dict() for t in self.themes],
            "manual_themes": [t.to_dict() for t in self.manual_themes],
        }

    @classmethod
    def from_dict(cls, data: dict) -> GameFacts:
        return cls(
            eco=data.get("eco", ""),
            opening_name=data.get("opening_name", ""),
            endgame=EndgameResult.from_dict(data.get("endgame") or {}),
            themes=[ThemeTag.from_dict(t) for t in data.get("themes") or []],
            manual_themes=[
                ThemeTag.from_dict(t) for t in data.get("manual_themes") or []
            ],
        )


@dataclass
class CacheEntry:
    """One game's finished output."""

    html: str
    #: ``href -> file contents`` for the diagrams this game produced. Diagrams
    #: are named by content, so two games reaching the same position store the
    #: same href twice and the book writes it once.
    diagrams: dict[str, str] = field(default_factory=dict)
    diagram_count: int = 0
    #: The ECO classification, kept because deriving it means replaying the
    #: game — the single most expensive thing done per game.
    eco: str | None = None
    opening_name: str | None = None
    #: Everything the indexes will ask about this game.
    facts: GameFacts = field(default_factory=GameFacts)

    def to_dict(self) -> dict:
        return {
            "html": self.html,
            "diagrams": self.diagrams,
            "diagram_count": self.diagram_count,
            "eco": self.eco,
            "opening_name": self.opening_name,
            "facts": self.facts.to_dict(),
        }

    @classmethod
    def from_dict(cls, data: dict) -> CacheEntry:
        return cls(
            html=data.get("html", ""),
            diagrams=dict(data.get("diagrams") or {}),
            diagram_count=int(data.get("diagram_count", 0)),
            eco=data.get("eco"),
            opening_name=data.get("opening_name"),
            facts=GameFacts.from_dict(data.get("facts") or {}),
        )


#: Fields the builder writes back onto the game, which must therefore not be
#: part of its identity. Classifying a game sets ``eco``; if that fed the
#: digest, building the same game twice in one session would compute two
#: different keys and never hit. The source tag is not lost by excluding them:
#: ``ECO`` and ``Opening`` are in ``headers`` too, and headers are hashed, so a
#: PGN that gains or changes an ECO tag still invalidates.
_DERIVED_FIELDS = ("eco", "opening_name")


def game_digest(game: Game) -> str:
    """A stable content hash of a game.

    Taken from the serialized model rather than from the PGN text, so a file
    reformatted or re-exported by another program does not invalidate a book
    whose games did not actually change.
    """
    data = {k: v for k, v in game.to_dict().items() if k not in _DERIVED_FIELDS}
    payload = json.dumps(
        data, sort_keys=True, ensure_ascii=False, separators=(",", ":")
    )
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()[:32]


@dataclass
class BuildCache:
    """Finished per-game output, keyed by content and options."""

    entries: dict[str, CacheEntry] = field(default_factory=dict)
    version: int = CACHE_VERSION
    hits: int = 0
    misses: int = 0

    #: Keys touched during the current build. Anything not touched belongs to
    #: a game that was deleted or edited, and :meth:`prune` drops it.
    _live: set[str] = field(default_factory=set, repr=False)

    # -- Lookup -------------------------------------------------------------

    @staticmethod
    def key(digest: str, number: int, fingerprint: str) -> str:
        """The cache key for a game.

        The game number is part of it because a book prints it: move game 12 to
        position 3 and its heading and anchor change, so its output does too.
        """
        return f"{digest}:{number}:{fingerprint}"

    def get(self, key: str) -> CacheEntry | None:
        entry = self.entries.get(key)
        self._live.add(key)
        if entry is None:
            self.misses += 1
        else:
            self.hits += 1
        return entry

    def put(self, key: str, entry: CacheEntry) -> None:
        self.entries[key] = entry
        self._live.add(key)

    def prune(self) -> int:
        """Drop entries not used by the last build; return how many went.

        Without this a cache grows by one entry per edit forever. Called at the
        end of a build, when ``_live`` is exactly the set of games in the book.
        """
        stale = [key for key in self.entries if key not in self._live]
        for key in stale:
            del self.entries[key]
        return len(stale)

    def begin(self) -> None:
        """Start a build: reset the counters and the live set."""
        self.hits = 0
        self.misses = 0
        self._live = set()

    @property
    def stats(self) -> dict[str, int]:
        return {"hits": self.hits, "misses": self.misses, "entries": len(self.entries)}

    # -- Persistence --------------------------------------------------------

    def to_dict(self) -> dict:
        return {
            "version": self.version,
            "entries": {k: v.to_dict() for k, v in self.entries.items()},
        }

    @classmethod
    def from_dict(cls, data: dict) -> BuildCache:
        """Load a cache, discarding it wholesale if it is from another version."""
        if int(data.get("version", 0)) != CACHE_VERSION:
            return cls()
        return cls(
            entries={
                k: CacheEntry.from_dict(v)
                for k, v in (data.get("entries") or {}).items()
            }
        )

    def save(self, path: str) -> None:
        """Write the cache, atomically enough that a crash cannot corrupt it."""
        directory = os.path.dirname(path)
        if directory:
            os.makedirs(directory, exist_ok=True)
        temporary = f"{path}.tmp"
        with open(temporary, "w", encoding="utf-8") as handle:
            json.dump(self.to_dict(), handle, ensure_ascii=False, separators=(",", ":"))
        os.replace(temporary, path)

    @classmethod
    def load(cls, path: str) -> BuildCache:
        """Read a cache from disk, or return an empty one.

        Any failure — missing, truncated, not JSON, written by a future
        version — yields an empty cache. A cache is an optimisation; it is
        never allowed to be the reason a build fails.
        """
        try:
            with open(path, encoding="utf-8") as handle:
                return cls.from_dict(json.load(handle))
        except (OSError, ValueError, TypeError, AttributeError, KeyError):
            # The last three are JSON of the wrong shape.
            return cls()
