"""Book templates.

A template is a stylesheet plus a few layout decisions. It never changes the
markup — the classes in chessbook/MARKUP.md are frozen — so a book can be
restyled after it is written, and a reader can override any of it.

The CSS here is deliberately conservative. EPUB readers disagree about floats,
`@supports`, and anything newer, so the templates use properties that have
worked for a decade and lean on `orphans`/`widows`/`page-break-inside` for the
things that actually matter in a chess book: a game header must not be stranded
at the foot of a page, and a diagram must never be split.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, field

from sigil_chess._core import call

__all__ = ["TEMPLATES", "Template", "available_templates", "load_template"]


@dataclass
class Template:
    """One book design."""

    identifier: str
    display_name: str
    description: str
    stylesheet: str
    diagram_size_mm: float = 45.0
    figurine: bool = True
    max_variation_depth: int = 0
    show_game_number: bool = True

    #: Run comments and variations into the paragraph rather than breaking one
    #: off for each. See TypesetOptions.run_in_prose.
    run_in_prose: bool = False

    #: Draw the starting position of a game that begins from a set-up position.
    #: True for the designs where that position is the point -- an exercise is
    #: the diagram, and a study is the diagram.
    diagram_start_position: bool = False

    @property
    def css(self) -> str:
        return call("layout.constants")["base_css"] + self.stylesheet

    def to_dict(self) -> dict:
        return {
            "id": self.identifier,
            "display_name": self.display_name,
            "description": self.description,
            "diagram_size_mm": self.diagram_size_mm,
            "figurine": self.figurine,
            "max_variation_depth": self.max_variation_depth,
            "diagram_start_position": self.diagram_start_position,
            "run_in_prose": self.run_in_prose,
        }


def available_templates() -> list[str]:
    return list(TEMPLATES)


def load_template(identifier: str) -> Template:
    """Return a template by identifier."""
    try:
        return TEMPLATES[identifier]
    except KeyError:
        raise ValueError(
            f"unknown template {identifier!r}; available: {', '.join(TEMPLATES)}"
        ) from None


@dataclass
class ChapterRule:
    """How games are grouped into chapters."""

    #: ``none`` keeps one flat sequence, ``header`` groups by a PGN tag,
    #: ``count`` cuts every N games.
    mode: str = "none"
    header: str = "Event"
    size: int = 20
    titles: dict[str, str] = field(default_factory=dict)

    def group(self, games: list) -> list[tuple[str, list]]:
        """Return ``[(chapter title, games)]`` in book order."""
        headers = [{"headers": game.headers} for game in games]
        grouped = call("layout.group", {"rule": asdict(self), "games": headers})
        return [(title, [games[index] for index in members]) for title, members in grouped]


TEMPLATES = {
    data["id"]: Template(identifier=data.pop("id"), **data) for data in call("layout.templates")
}
