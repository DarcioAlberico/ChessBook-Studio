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

import hashlib
import json
from dataclasses import asdict, dataclass, field

from sigil_chess.core.eco import classify_game
from sigil_chess.core.game import Game
from sigil_chess.core.pgn import game_to_pgn
from sigil_chess.core.translation import protect_game, snapshot_svg
from sigil_chess.layout.basic import (
    DIAGRAM_MODES,
    _figurine_assets,
    _font_assets,
)
from sigil_chess.layout.cache import BuildCache, CacheEntry, GameFacts, game_digest
from sigil_chess.layout.epub import EpubBuilder, xml_escape
from sigil_chess.layout.indexes import INDEX_KINDS, build_index
from sigil_chess.layout.templates import ChapterRule, load_template
from sigil_chess.layout.typeset import TypesetOptions, typeset_game
from sigil_chess.render.fontdiag import FontDiagramOptions, render_font_diagram
from sigil_chess.render.svg import RenderOptions, render_svg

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
    build_games = (
        [protect_game(game) for game in games]
        if plan.translation_mode
        else games
    )
    if plan.diagram_mode not in DIAGRAM_MODES:
        raise ValueError(
            f"unknown diagram mode {plan.diagram_mode!r}; "
            f"expected one of {', '.join(DIAGRAM_MODES)}"
        )
    template = load_template(plan.template)

    builder = EpubBuilder(
        title=plan.title, author=plan.author, language=plan.language
    )
    diagram_files: dict[str, str] = {}
    diagram_total = 0

    # Before any game is set: the family has to be known while the moves are
    # being marked up, and whether it can be embedded at all is only settled by
    # trying. A failure here costs the book its Informator look and nothing
    # else -- `figurine_css` stays empty and the Unicode symbols are used.
    figurine_css, figurine_family_name = "", ""
    font_warnings: list[str] = []
    if not plan.translation_mode and plan.figurine and plan.figurine_font:
        figurine_css, figurine_family_name, font_warnings = _figurine_assets(
            _font_options(plan), builder
        )

    typeset_options = TypesetOptions(
        notation_language=plan.notation_language,
        figurine=plan.figurine,
        figurine_font_family=figurine_family_name,
        castling=plan.castling,
        max_variation_depth=template.max_variation_depth,
        show_game_number=template.show_game_number,
        diagram_start_position=template.diagram_start_position,
        run_in_prose=template.run_in_prose,
    )
    fingerprint = _fingerprint(plan, template, figurine_family_name)
    if cache is not None:
        cache.begin()

    number = 0
    chapters = plan.chapters.group(build_games)
    #: Parallel to the *book order* of games, which is what the indexes number
    #: against — not to the order they arrived in.
    ordered: list[Game] = []
    facts: list[GameFacts] = []
    for chapter_index, (chapter_title, chapter_games) in enumerate(chapters, start=1):
        sections = []
        for game in chapter_games:
            number += 1
            # Applied before hashing, so a change to the spacing rule shows up
            # in the game's own content rather than needing a separate check.
            _apply_auto_diagrams(game, plan.auto_diagram_every)
            html, produced, count, known = _typeset_one(
                game, number, plan, template, typeset_options, fingerprint, cache
            )
            if plan.translation_mode:
                html = html.replace("</header>", "</header>" + snapshot_svg(game), 1)
            diagram_total += count
            for href, content in produced.items():
                diagram_files.setdefault(href, content)
            sections.append(html)
            ordered.append(game)
            facts.append(known)

        builder.add(
            f"Text/chapter_{chapter_index:03d}.xhtml",
            _chapter_document(chapter_index, chapter_title, sections, plan),
            in_spine=True,
        )

    for href, svg in diagram_files.items():
        builder.add(href, svg)

    for kind in plan.indexes:
        builder.add(
            f"Text/index_{kind}.xhtml",
            build_index(
                kind,
                ordered,
                href_for=_index_href(chapters),
                aliases=plan.player_aliases,
                facts=facts,
            ),
            in_spine=True,
        )

    stylesheet = template.css
    # The one place the chosen diagram size becomes a width on the page. The
    # SVG already carries this size intrinsically, but a stylesheet rule wins
    # over an image's own dimensions, so it has to agree -- and when nine
    # templates each wrote their own millimetres, it did not.
    size_mm = plan.diagram_size_mm or template.diagram_size_mm
    if size_mm:
        stylesheet += f"\n.cb-diagram img {{ width: {size_mm:g}mm; }}\n"

    embedded: list[str] = []
    warnings: list[str] = list(font_warnings)
    if not plan.translation_mode and plan.diagram_mode in ("font", "font-with-svg-fallback"):
        extra, embedded, diagram_warnings = _font_assets(
            _font_options(plan, template), builder
        )
        stylesheet += "\n" + extra
        warnings += diagram_warnings
    if figurine_css:
        stylesheet += "\n" + figurine_css
        embedded.append(figurine_family_name)

    builder.add("Styles/chessbook.css", stylesheet)

    if plan.keep_source:
        for index, game in enumerate(build_games, start=1):
            builder.add(f"chess/games/game_{index:04d}.pgn", game_to_pgn(game))
        builder.add(
            "chess/project.json",
            json.dumps(plan.to_project(), indent=2, ensure_ascii=False) + "\n",
        )

    stats: dict[str, int] = {}
    if cache is not None:
        cache.prune()
        stats = cache.stats

    return BuiltBook(
        files=builder.build(),
        game_count=len(games),
        chapter_count=len(chapters),
        diagram_count=diagram_total,
        unique_diagrams=len(diagram_files),
        index_count=len(plan.indexes),
        embedded_fonts=embedded,
        warnings=warnings,
        cache_stats=stats,
    )


# --------------------------------------------------------------------------
# Per-game work, cached
# --------------------------------------------------------------------------


def _typeset_one(
    game: Game,
    number: int,
    plan: BookSpec,
    template,
    typeset_options: TypesetOptions,
    fingerprint: str,
    cache: BuildCache | None,
) -> tuple[str, dict[str, str], int, GameFacts]:
    """Produce one game's XHTML, diagrams and index facts, cached where possible.

    Returns ``(html, {href: file}, diagram count, facts)``. The diagrams go
    into a per-game dictionary rather than straight into the book's, because
    that dictionary is what gets stored: a cached game has to be able to
    reinstate its own images without the renderer running.
    """
    key = ""
    if cache is not None:
        key = BuildCache.key(game_digest(game), number, fingerprint)
        entry = cache.get(key)
        if entry is not None:
            # The ECO code was derived on the miss and is restored here: the
            # game header prints it, and re-deriving it would undo most of
            # what the cache saved.
            game.eco = entry.eco
            game.opening_name = entry.opening_name
            return entry.html, entry.diagrams, entry.diagram_count, entry.facts

    _classify_one(game, plan.classify_eco)
    produced: dict[str, str] = {}
    result = typeset_game(
        game,
        number,
        typeset_options,
        diagram_renderer=(
            None
            if plan.translation_mode
            else _make_renderer(plan, template, produced)
        ),
    )
    count = len(result.diagram_fens)
    # Derived after typesetting, so the diagram requests the auto rule added
    # are already in place for the positions index.
    facts = GameFacts.derive(game)

    if cache is not None:
        cache.put(
            key,
            CacheEntry(
                html=result.html,
                diagrams=dict(produced),
                diagram_count=count,
                eco=game.eco,
                opening_name=game.opening_name,
                facts=facts,
            ),
        )
    return result.html, produced, count, facts


def _fingerprint(plan: BookSpec, template, figurine_family: str = "") -> str:
    """A digest of every option that changes a single game's output.

    Deliberately narrow. Title, author, chapter rule and index selection are
    left out because they cannot change the XHTML of a game section — folding
    them in would invalidate every game whenever a book is retitled.

    *figurine_family* is the resolved family rather than the ``figurine_font``
    flag, because it is the resolved value that reaches the markup: a book
    whose chess font stopped being installed falls back to Unicode figurines,
    and a cache keyed on the flag would serve it the font-figurine markup it
    wrote yesterday, naming a family the book no longer carries.
    """
    parts = (
        str(CACHE_INPUTS_VERSION),
        plan.template,
        plan.notation_language,
        str(plan.figurine),
        figurine_family,
        plan.castling,
        plan.diagram_mode,
        str(plan.diagram_size_mm or template.diagram_size_mm),
        plan.diagram_orientation,
        str(plan.diagram_coordinates),
        str(plan.auto_diagram_every),
        plan.font_profile,
        plan.font_border,
        plan.classify_eco,
        str(template.max_variation_depth),
        str(template.show_game_number),
    )
    return hashlib.sha256("\x1f".join(parts).encode("utf-8")).hexdigest()[:16]


#: Bumped when the list of options above changes shape, so that a cache written
#: by an older build cannot match a key it would compute differently.
#: Bumped whenever the typesetter's output changes shape for inputs that would
#: otherwise fingerprint the same. 2: games starting from a set-up position can
#: now carry a diagram of that position, so a cache written before this would
#: hand back an exercise with its diagram missing.
#: 3: the SVG no longer draws its own side-to-move square, because the caption
#: already carries one and every diagram was showing it twice. A cache written
#: before this holds the doubled SVGs.
#: 4: comments are set in the book's notation.
CACHE_INPUTS_VERSION = 4


# --------------------------------------------------------------------------
# Diagrams
# --------------------------------------------------------------------------


def _make_renderer(plan: BookSpec, template, sink: dict[str, str]):
    """Build the callback the typesetter uses wherever a diagram belongs.

    Takes a FEN rather than a move, which is all it ever used. The difference
    matters for a game that starts from a set-up position: the position the
    reader has to solve belongs to no move, so a renderer that could only be
    handed a move could never draw it -- and in an exercise book that position
    is the entire content.
    """
    size = plan.diagram_size_mm or template.diagram_size_mm
    svg_options = RenderOptions(
        size_mm=size,
        orientation=plan.diagram_orientation,
        coordinates=plan.diagram_coordinates,
        # The book draws the side-to-move square itself, in the caption, where
        # it is the one marker that serves all three diagram modes -- a font
        # board has no picture to put it inside. Left on, the SVG would draw a
        # second one and every diagram in every SVG book would carry the mark
        # twice, which is exactly how it looked in a reader.
        side_to_move="none",
    )
    font_options = FontDiagramOptions(
        profile=plan.font_profile,
        orientation=plan.diagram_orientation,
        border=plan.font_border,
    )
    wants_font = plan.diagram_mode in ("font", "font-with-svg-fallback")
    wants_svg = plan.diagram_mode in ("svg", "font-with-svg-fallback")

    def render(position: str) -> str:
        parts: list[str] = []
        original = position
        fen = position

        if wants_font:
            text = render_font_diagram(fen, font_options)
            fen = text.fen
            parts.append(text.to_xhtml())

        if wants_svg:
            result = render_svg(fen, svg_options)
            href = f"Images/dg_{result.cache_key}.svg"
            sink.setdefault(href, result.svg)
            fen = result.fen
            css = "cb-svg-fallback" if wants_font else "cb-svg"
            parts.append(
                f'<img class="{css}" src="../{href}" '
                f'alt="{xml_escape(result.alt_text)}"/>'
            )

        stm = "b" if " b " in original else "w"
        marker = (
            '<figcaption class="cb-diagram-caption">'
            f'<span class="cb-stm-marker" aria-label="'
            f'{"Black" if stm == "b" else "White"} to move"></span>'
            "</figcaption>"
        )
        return (
            f'<figure class="cb-diagram" data-fen="{xml_escape(fen)}" '
            f'data-stm="{stm}" data-mode="{plan.diagram_mode}">'
            f'{"".join(parts)}{marker}</figure>'
        )

    return render


def _classify_one(game: Game, mode: str) -> None:
    """Fill in one game's ECO code in place.

    Derived codes only replace an existing tag under ``always``; under
    ``missing`` a PGN that already classified its games is trusted, since
    published sources usually know their own openings better than a 151-entry
    table does.
    """
    if mode == "never":
        return
    if mode not in ("missing", "always"):
        raise ValueError(
            f"unknown ECO mode {mode!r}; expected missing, always or never"
        )
    if mode == "missing" and game.eco:
        return

    found = classify_game(game, prefer_header=False)
    if found.is_known:
        game.eco = found.code
        if not game.opening_name:
            game.opening_name = found.name


def _apply_auto_diagrams(game: Game, every: int) -> None:
    """Mark main-line moves for a diagram at a fixed spacing.

    Diagrams the PGN asked for are left exactly where they are; automatic ones
    only fill the gaps, and the counter resets at each so two never land
    adjacent.
    """
    if every <= 0:
        return
    from sigil_chess.core.game import DiagramRequest

    since = 0
    for move in game.moves:
        if move.diagram is not None:
            since = 0
            continue
        since += 1
        if since >= every:
            move.diagram = DiagramRequest(origin="auto")
            since = 0


# --------------------------------------------------------------------------
# Documents
# --------------------------------------------------------------------------


def _chapter_document(
    index: int, title: str, sections: list[str], plan: BookSpec
) -> str:
    heading = (
        f'<h1 class="cb-chapter-title">{xml_escape(title)}</h1>\n' if title else ""
    )
    label = title or plan.title
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        "<!DOCTYPE html>\n"
        '<html xmlns="http://www.w3.org/1999/xhtml" '
        f'lang="{xml_escape(plan.language)}" xml:lang="{xml_escape(plan.language)}">\n'
        "<head>\n"
        f"  <title>{xml_escape(label)}</title>\n"
        '  <meta charset="utf-8"/>\n'
        '  <link rel="stylesheet" type="text/css" href="../Styles/chessbook.css"/>\n'
        "</head>\n"
        "<body>\n"
        f'<section class="cb-chapter" id="chapter-{index}">\n'
        f"{heading}"
        + "\n".join(sections)
        + "\n</section>\n</body>\n</html>\n"
    )


def _index_href(chapters: list[tuple[str, list[Game]]]):
    """Map a game number to the chapter file it ended up in."""
    location: dict[int, int] = {}
    number = 0
    for chapter_index, (_title, chapter_games) in enumerate(chapters, start=1):
        for _ in chapter_games:
            number += 1
            location[number] = chapter_index

    def href(game_number: int) -> str:
        chapter = location.get(game_number, 1)
        return f"chapter_{chapter:03d}.xhtml#game-{game_number:03d}"

    return href


def _font_options(plan: BookSpec, template=None):
    """Adapt a BookSpec to what the Phase 2 font helper expects."""
    from sigil_chess.layout.basic import BookOptions

    size = plan.diagram_size_mm
    if not size and template is not None:
        size = template.diagram_size_mm

    return BookOptions(
        font_board_mm=size or 0.0,
        diagram_mode=plan.diagram_mode,
        font_profile=plan.font_profile,
        font_border=plan.font_border,
        embed_font=plan.embed_font,
        # The figurine font is addressed by the letters this book prints, so
        # its subset depends on the notation language.
        notation_language=plan.notation_language,
        figurine_font=plan.figurine_font,
    )


# Re-exported so callers do not have to reach into indexes.py for it.
__all__ += ["INDEX_KINDS"]
