"""Building a whole book.

The Phase 3 builder. Where :func:`sigil_chess.layout.basic.build_book` produced
one document per game and stopped, this one produces a book: chapters, a chosen
template, generated indexes, and the source PGN kept inside so the book can be
rebuilt from itself.

That last part is the difference between a converter and an editor. A book
built here carries ``chess/games/*.pgn`` and ``chess/project.json`` alongside
its chapters, so a year later the application can reopen it, change the diagram
size, and rebuild — without the author having to find the original files.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, field

from sigil_chess._core import call
from sigil_chess.core.game import Game
from sigil_chess.layout.cache import BuildCache, CacheEntry
from sigil_chess.layout.templates import ChapterRule

#: Part of every cache key; raised when the typesetter's output changes.
CACHE_INPUTS_VERSION = call("layout.constants")["cache_inputs_version"]

__all__ = ["BookSpec", "BuiltBook", "build"]


PROJECT_SCHEMA = 1


@dataclass
class BookSpec:
    """Everything that decides what a book looks like and contains."""

    title: str = "Chess Games"
    author: str = ""
    language: str = "en"
    template: str = "nic-classic"

    notation_language: str = "en"
    figurine: bool = True
    #: Set figurines with the chess font named by ``font_profile`` instead of
    #: the Unicode symbols — the Informator look. Independent of
    #: ``diagram_mode``: figurines are a text choice, diagrams a picture one.
    figurine_font: bool = False
    castling: str = "O-O"

    diagram_mode: str = "svg"
    diagram_size_mm: float = 0.0  # 0 means "whatever the template says"
    diagram_orientation: str = "white"
    diagram_coordinates: bool = False
    auto_diagram_every: int = 0
    font_profile: str = "chessmerida"
    font_border: str = "thin"
    embed_font: bool = True

    chapters: ChapterRule = field(default_factory=ChapterRule)
    indexes: list[str] = field(default_factory=lambda: ["players", "openings", "games"])
    player_aliases: dict[str, list[str]] = field(default_factory=dict)

    #: Fill in a missing ECO code by replaying the game. ``"always"`` also
    #: overrides the PGN's own tag, which is how a book gets consistent codes
    #: across a file whose tags came from several sources.
    classify_eco: str = "missing"  # missing | always | never

    #: Keep the source PGN and project file inside the book. Turning this off
    #: produces a smaller, final EPUB that cannot be rebuilt from itself.
    keep_source: bool = True

    #: Prepare an EPUB for an online translator. Headers are obfuscated and
    #: diagrams/fonts are deliberately omitted until the translation is
    #: finalized by the rebuild action.
    translation_mode: bool = False

    #: What the author recorded about fonts, e.g. ``{"licensed": [...]}``. The
    #: validator reads it; the builder only has to carry it through a rebuild.
    fonts: dict = field(default_factory=dict)

    def to_project(self) -> dict:
        data = asdict(self)
        data["chapters"] = asdict(self.chapters)
        return {"schema": PROJECT_SCHEMA, **data}

    @classmethod
    def from_project(cls, data: dict) -> BookSpec:
        payload = {k: v for k, v in data.items() if k not in ("schema", "chapters")}
        spec = cls(**payload)
        chapters = data.get("chapters") or {}
        if chapters:
            spec.chapters = ChapterRule(**chapters)
        return spec


@dataclass
class BuiltBook:
    """A finished book and a record of what went into it."""

    files: dict[str, bytes]
    game_count: int
    chapter_count: int
    diagram_count: int
    unique_diagrams: int
    index_count: int
    embedded_fonts: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    #: ``{"hits": n, "misses": n, "entries": n}`` when a cache was supplied.
    #: ``hits`` is the number of games that were not typeset again.
    cache_stats: dict[str, int] = field(default_factory=dict)

    @property
    def total_bytes(self) -> int:
        return sum(len(v) for v in self.files.values())

    @property
    def reused_games(self) -> int:
        return self.cache_stats.get("hits", 0)


def build(
    games: list[Game],
    spec: BookSpec | None = None,
    *,
    cache: BuildCache | None = None,
) -> BuiltBook:
    """Build a complete book from *games*.

    Pass a :class:`~sigil_chess.layout.cache.BuildCache` to reuse the output of
    games that have not changed since the last build. The result is
    byte-identical either way — the cache decides how the bytes are obtained,
    never what they are.
    """
    plan = spec or BookSpec()
    reply = call(
        "layout.build",
        {
            "games": games,
            "spec": plan.to_project(),
            "cache": None if cache is None else cache.to_dict()["entries"],
        },
    )
    printed, changes = reply.pop("games"), reply.pop("cache")
    if not plan.translation_mode:
        # A book prints the classification, and so does whatever shows its games.
        for game, (eco, opening_name) in zip(games, printed, strict=True):
            game.eco, game.opening_name = eco, opening_name
    if cache is not None:
        cache.begin()
        for key in changes["live"]:
            added = changes["added"].get(key)
            cache.put(key, CacheEntry.from_dict(added) if added else cache.entries[key])
        cache.prune()
        cache.hits = reply["cache_stats"]["hits"]
        cache.misses = reply["cache_stats"]["misses"]
    return BuiltBook(**reply)
