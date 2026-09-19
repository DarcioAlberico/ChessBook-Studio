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

from dataclasses import dataclass, field

__all__ = ["TEMPLATES", "Template", "available_templates", "load_template"]

# The shared foundation. Templates add to it rather than repeating it.
_BASE = """
/* ChessBook Studio. Class names are the contract -- see chessbook/MARKUP.md.
   Restyle anything; rename nothing. */
body { margin: 0 6%; }

.cb-chapter-title { page-break-before: always; }

.cb-game            { margin: 1.6em 0 2.2em; }
.cb-game-header     { page-break-inside: avoid; page-break-after: avoid;
                      margin-bottom: .9em; }
.cb-game-header p   { margin: .1em 0; }
.cb-elo             { float: right; }

.cb-line            { orphans: 2; widows: 2; margin: .3em 0; }
.cb-movenum         { white-space: nowrap; }
.cb-move            { white-space: nowrap; }
.cb-comment         { orphans: 2; widows: 2; margin: .4em 0; }
.cb-nag             { white-space: nowrap; }

.cb-diagram         { page-break-inside: avoid; text-align: center;
                      margin: 1em auto; }
/* The width is written by the builder, from the size the book asked for --
   see layout/book.py. A literal here would override the reader's choice, and
   did: nine templates each pinned their own millimetres, so the diagram-size
   control moved a number in the SVG and nothing on the page. */
.cb-diagram img     { max-width: 100%; height: auto; }
.cb-diagram-caption { position: absolute; right: -1.1em; top: 50%;
                      margin-top: -.3em; font-size: .8em; line-height: 1; }
.cb-diagram { position: relative; }
.cb-stm-marker      { display: inline-block; width: .55em; height: .55em;
                      border: 1px solid currentColor; vertical-align: middle; }
.cb-diagram[data-stm="b"] .cb-stm-marker { background: currentColor; }

.cb-result          { text-align: right; margin-top: .4em; }

.cb-index-title     { page-break-before: always; }
.cb-index-entry     { margin: .15em 0; text-indent: -1.2em; padding-left: 1.2em;
                      orphans: 2; widows: 2; }
/* The name and its references are adjacent spans with nothing between them,
   so without this the first number runs into the name: "Carlsen, Magnus1 2",
   and in the games index a result and a reference fused into "1-01". */
.cb-index-refs      { margin-left: .5em; }
/* A group heading looked exactly like an entry, which is the one thing it
   must not do -- it is the letter or the volume the entries below it sit in. */
.cb-index-heading   { font-weight: 700; margin: .8em 0 .2em; text-indent: 0;
                      padding-left: 0; page-break-after: avoid; }
.cb-ref             { text-decoration: none; margin-right: .35em; }
.cb-ref-black       { font-style: italic; }
"""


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
        return _BASE + self.stylesheet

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


_NIC_CLASSIC = """
/* nic-classic: the modern annotated-games look. Bold main line, roman prose,
   variations stepping down a size per level. */
body            { font-family: Georgia, "Source Serif 4", serif; line-height: 1.45; }

.cb-game-number { font-weight: 700; font-size: 1.15em; }
.cb-game-header { border-left: 3px solid currentColor; padding-left: .6em; }
.cb-name        { font-variant: small-caps; font-weight: 700; }
.cb-elo         { font-size: .82em; opacity: .75; }
.cb-event       { font-size: .9em; }
.cb-opening     { font-size: .9em; }
.cb-eco         { font-weight: 700; }
.cb-annotator   { font-size: .85em; font-style: italic; }

.cb-mainline    { font-weight: 700; }
.cb-comment     { font-weight: 400; }
.cb-variation   { font-weight: 400; font-size: .92em; }
.cb-depth-2     { font-size: .88em; }
.cb-depth-3     { font-size: .85em; font-style: italic; }

.cb-result      { font-weight: 700; }
"""

_INFORMATOR = """
/* informator: notation-first, almost no prose. Tight leading, small type,
   variations barely distinguished because there are so many of them. */
body            { font-family: "Times New Roman", Times, serif; line-height: 1.25;
                  font-size: .95em; }

.cb-game-header { text-align: center; border: 0; padding: 0; }
.cb-game-number { font-weight: 700; }
.cb-name        { font-variant: small-caps; }
.cb-elo         { float: none; font-size: .8em; margin-right: .4em; }
.cb-annotator   { font-size: .8em; }

.cb-line        { margin: .15em 0; }
.cb-mainline    { font-weight: 700; }
.cb-variation   { font-weight: 400; font-size: .95em; }
.cb-comment     { font-size: .9em; margin: .2em 0; }

.cb-diagram     { margin: .6em auto; }
"""

_EVERYMAN = """
/* everyman: prose-led instruction. Larger diagrams, generous leading, moves
   set in the same weight as the text so reading is continuous. */
body            { font-family: Palatino, "Palatino Linotype", Georgia, serif;
                  line-height: 1.6; }

.cb-game-header { border-bottom: 1px solid currentColor; padding-bottom: .4em; }
.cb-game-number { font-weight: 700; font-size: 1.3em; }
.cb-name        { font-weight: 700; }

.cb-mainline    { font-weight: 700; }
.cb-comment     { margin: .7em 0; }
.cb-variation   { font-size: .95em; }

.cb-diagram     { margin: 1.4em auto; }
"""

_PUZZLE_BOOK = """
/* puzzle-book: the diagram is the content. Header shrunk to a number, moves
   hidden until the reader chooses to see them. */
body            { font-family: Georgia, serif; line-height: 1.45; }

.cb-game-header { text-align: center; border: 0; padding: 0; }
.cb-game-number { font-weight: 700; font-size: 1.4em; }
.cb-player, .cb-event, .cb-opening, .cb-annotator { display: none; }

.cb-diagram     { margin: 1.2em auto; }
.cb-moves       { font-size: .9em; }
.cb-result      { display: none; }
"""

_NIC_YEARBOOK = """
/* nic-yearbook: opening theory. The variation is the subject and the players
   are the evidence, so the ECO code leads and the names shrink to a credit
   line. Everything is tight -- a survey packs a dozen games onto a spread. */
body            { font-family: "Times New Roman", Times, serif; line-height: 1.28;
                  font-size: .95em; }

.cb-game        { margin: 1em 0 1.4em; }
.cb-game-header { border: 0; padding: 0; margin-bottom: .5em;
                  border-bottom: 1px solid currentColor; padding-bottom: .3em; }
.cb-game-number { display: none; }

/* The opening line is the headline: code first, at heading size. */
.cb-opening     { font-size: 1.15em; margin-bottom: .2em; }
.cb-eco         { font-weight: 700; letter-spacing: .04em; }
.cb-opening-name { font-weight: 700; }

.cb-player      { display: inline; font-size: .85em; }
.cb-name        { font-variant: small-caps; }
.cb-elo         { float: none; font-size: .9em; opacity: .7; margin-right: .4em; }
.cb-event       { font-size: .82em; opacity: .8; }
.cb-annotator   { font-size: .82em; font-style: italic; }

.cb-line        { margin: .12em 0; }
.cb-mainline    { font-weight: 700; }
.cb-variation   { font-weight: 400; font-size: .95em; }
.cb-depth-2     { font-size: .93em; }
.cb-comment     { font-size: .9em; margin: .25em 0; }

/* Diagrams are reference marks between lines, not illustrations. */
.cb-diagram     { margin: .5em auto; }
.cb-diagram-caption { font-size: .7em; }

.cb-result      { display: inline; margin: 0 0 0 .4em; font-weight: 700; }
"""

_QUALITY_CHESS = """
/* quality-chess: the modern instructional hardback. Sans-serif furniture
   around a serif text, generous air, and diagrams big enough to read from a
   chair. Variations step down in size but stay roman -- italic at this leading
   is harder to read than smaller roman. */
body            { font-family: "Source Serif 4", Georgia, serif; line-height: 1.55; }

.cb-chapter-title { font-family: "Source Sans 3", Helvetica, Arial, sans-serif;
                    font-weight: 700; letter-spacing: -.01em; margin-bottom: 1.2em; }

.cb-game        { margin: 2em 0 2.6em; }
.cb-game-header { font-family: "Source Sans 3", Helvetica, Arial, sans-serif;
                  border: 0; padding: 0 0 .5em; margin-bottom: 1em;
                  border-bottom: 2px solid currentColor; }
.cb-game-number { font-weight: 700; font-size: 1.5em; line-height: 1.1; }
.cb-name        { font-weight: 700; font-size: 1.05em; }
.cb-elo         { font-size: .8em; opacity: .6; }
.cb-event       { font-size: .85em; opacity: .8; }
.cb-opening     { font-size: .85em; }
.cb-eco         { font-weight: 700; }
.cb-annotator   { font-size: .85em; font-style: italic; }

.cb-line        { margin: .45em 0; }
.cb-mainline    { font-weight: 700; }
.cb-comment     { margin: .8em 0; }
.cb-variation   { font-weight: 400; font-size: .94em; }
.cb-depth-2     { font-size: .9em; padding-left: .8em; }
.cb-depth-3     { font-size: .87em; padding-left: 1.6em; }

.cb-diagram     { margin: 1.5em auto; }
.cb-diagram-caption { font-family: "Source Sans 3", Helvetica, Arial, sans-serif;
                      font-size: .75em; }

.cb-result      { font-weight: 700; font-size: 1.05em; }

.cb-index-title { font-family: "Source Sans 3", Helvetica, Arial, sans-serif; }
"""

_TOURNAMENT_BULLETIN = """
/* tournament-bulletin: printed overnight and read at the board. One line of
   header, no ornament, as many games to the page as will fit. Nothing here is
   decorative; if it does not help someone find round 7 board 3, it is gone. */
body            { font-family: "DejaVu Sans", Verdana, Geneva, sans-serif;
                  line-height: 1.22; font-size: .88em; margin: 0 4%; }

.cb-game        { margin: .7em 0 1em; page-break-inside: auto; }
.cb-game-header { border: 0; padding: 0; margin-bottom: .25em; }
.cb-game-number { display: inline; font-weight: 700; }
.cb-game-number:after { content: "."; }

/* Players on one line, as a pairing sheet writes them. */
.cb-player      { display: inline; }
.cb-white:after { content: " \\2013 "; }
.cb-name        { font-weight: 700; }
.cb-elo         { float: none; font-weight: 400; font-size: .85em; opacity: .7;
                  margin-right: .4em; }

.cb-event       { display: inline; font-size: .85em; opacity: .75; }
.cb-opening     { display: inline; font-size: .85em; }
.cb-eco         { font-weight: 700; }
.cb-annotator   { font-size: .8em; font-style: italic; }

.cb-line        { margin: .1em 0; }
.cb-mainline    { font-weight: 400; }   /* nothing is bold: everything is moves */
.cb-variation   { font-size: .95em; opacity: .85; }
.cb-comment     { font-size: .9em; margin: .15em 0; }

.cb-diagram     { margin: .4em auto; }
/* Compact, not gone: the caption carries the side-to-move marker, and it
   is the only one -- the SVG stopped drawing its own. */
.cb-diagram-caption { font-size: .65em; margin: 0; line-height: 1; }

.cb-result      { display: inline; text-align: left; margin: 0 0 0 .4em;
                  font-weight: 700; }
"""

_TIERED = """
/* tiered: the depth of a line is readable without counting brackets. Bold main
   line, roman prose, italic variations, and sub-variations tinted as well as
   italic. A reader who lands mid-page knows where they are from the type alone.

   The tint is #2E6DA4 and not a lighter blue on purpose. Measured against
   white, #7EC8E3 -- the blue people mean when they say "light blue" -- gives a
   contrast ratio of 1.87 and #4A90D9 gives 3.34; WCAG AA wants 4.5 for text
   this size. #2E6DA4 measures 5.47 and still reads blue. On an e-reader at low
   brightness that difference is the line being readable or not.

   It is set with `color`, which a reader in dark mode overrides along with
   everything else; the italic survives either way, so the tier is never
   carried by colour alone. */
body            { font-family: Georgia, "Source Serif 4", serif; line-height: 1.45; }

.cb-game-number { font-weight: 700; font-size: 1.15em; }
.cb-game-header { border-left: 3px solid currentColor; padding-left: .6em; }
.cb-name        { font-variant: small-caps; font-weight: 700; }
.cb-elo         { font-size: .82em; opacity: .75; }
.cb-event       { font-size: .9em; }
.cb-opening     { font-size: .9em; }
.cb-eco         { font-weight: 700; }
.cb-annotator   { font-size: .85em; font-style: italic; }

.cb-mainline    { font-weight: 700; font-style: normal; }
.cb-comment     { font-weight: 400; font-style: normal; }

.cb-variation   { font-weight: 400; font-style: italic; font-size: .95em; }
/* The move number inherits the main line's weight otherwise, so "12." comes
   out bold inside an italic variation. */
.cb-variation .cb-movenum { font-weight: 400; }

.cb-depth-2,
.cb-depth-3,
.cb-depth-4,
.cb-depth-5     { font-style: italic; color: #2E6DA4; }
.cb-depth-3     { font-size: .93em; }
.cb-depth-4,
.cb-depth-5     { font-size: .91em; }

.cb-result      { font-weight: 700; }
"""

_FLOWING = """
/* flowing: the tiered typography, set as continuous prose.

   The move, its note and its variation stay in one paragraph, which is how the
   PGN was written and how a printed book sets it. The default design breaks a
   paragraph at every comment and every variation, and a heavily annotated game
   comes out as a column of one-line paragraphs.

   Comments are spans here, not blocks, so they need their own spacing: a
   run-in note wants a little air before it and none after, or it welds itself
   to the move that follows. */
body            { font-family: Georgia, "Source Serif 4", serif; line-height: 1.5; }

.cb-game-number { font-weight: 700; font-size: 1.15em; }
.cb-game-header { border-left: 3px solid currentColor; padding-left: .6em; }
.cb-name        { font-variant: small-caps; font-weight: 700; }
.cb-elo         { font-size: .82em; opacity: .75; }
.cb-event       { font-size: .9em; }
.cb-opening     { font-size: .9em; }
.cb-eco         { font-weight: 700; }
.cb-annotator   { font-size: .85em; font-style: italic; }

.cb-run-in      { text-align: justify; margin: .5em 0; }

.cb-mainline    { font-weight: 700; font-style: normal; }

/* The note is prose in the middle of notation: it drops the bold and the
   italic both, so it reads as the one thing on the line that is a sentence. */
.cb-comment     { font-weight: 400; font-style: normal; }
.cb-run-in .cb-comment { margin-left: .15em; }

.cb-variation   { font-weight: 400; font-style: italic; font-size: .95em; }
.cb-variation .cb-movenum { font-weight: 400; }

.cb-depth-2,
.cb-depth-3,
.cb-depth-4,
.cb-depth-5     { font-style: italic; color: #2E6DA4; }

/* A sub-variation run into a sentence has no indent to place it, so the tint
   and the italic are doing all the work. Both, never one: a reader who cannot
   tell the colour still has the italic. */
.cb-run-in .cb-depth-2,
.cb-run-in .cb-depth-3 { font-size: 1em; }

.cb-result      { font-weight: 700; }
"""

TEMPLATES: dict[str, Template] = {
    template.identifier: template
    for template in (
        Template(
            "nic-classic",
            "Annotated Games",
            "Bold main line, roman prose, nested variations. The default.",
            _NIC_CLASSIC,
            diagram_size_mm=45.0,
        ),
        Template(
            "flowing",
            "Flowing Analysis",
            "The tiered typography set as continuous prose: the move, its note "
            "and its variation share a paragraph, as in the PGN. A move's "
            "second variation starts a new one.",
            _FLOWING,
            diagram_size_mm=45.0,
            run_in_prose=True,
        ),
        Template(
            "tiered",
            "Tiered Variations",
            "Bold main line, roman prose, italic variations, tinted "
            "sub-variations. The depth of a line reads off the type.",
            _TIERED,
            diagram_size_mm=45.0,
        ),
        Template(
            "informator",
            "Informator",
            "Notation-first and dense, for survey and reference volumes.",
            _INFORMATOR,
            diagram_size_mm=38.0,
            max_variation_depth=4,
        ),
        Template(
            "everyman",
            "Instructional",
            "Prose-led with large diagrams, for teaching books.",
            _EVERYMAN,
            diagram_size_mm=60.0,
        ),
        Template(
            "puzzle-book",
            "Exercises",
            "Diagram-first, headers suppressed, for exercise collections.",
            _PUZZLE_BOOK,
            diagram_size_mm=70.0,
            show_game_number=True,
            diagram_start_position=True,
        ),
        Template(
            "nic-yearbook",
            "Opening Survey",
            "Theory-first: the ECO code leads and the players are a credit line.",
            _NIC_YEARBOOK,
            diagram_size_mm=34.0,
            max_variation_depth=5,
        ),
        Template(
            "quality-chess",
            "Modern Hardback",
            "Generous instructional layout with large diagrams and sans-serif furniture.",
            _QUALITY_CHESS,
            diagram_size_mm=65.0,
            max_variation_depth=3,
        ),
        Template(
            "tournament-bulletin",
            "Bulletin",
            "Compact and unornamented, for same-day tournament bulletins.",
            _TOURNAMENT_BULLETIN,
            diagram_size_mm=32.0,
            max_variation_depth=2,
        ),
    )
}


def available_templates() -> list[str]:
    return list(TEMPLATES)


def load_template(identifier: str) -> Template:
    """Return a template by identifier."""
    try:
        return TEMPLATES[identifier]
    except KeyError:
        known = ", ".join(TEMPLATES)
        raise ValueError(
            f"unknown template {identifier!r}; available: {known}"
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
        if not games or self.mode == "none":
            return [("", list(games))]

        if self.mode == "count":
            step = max(1, self.size)
            return [
                (f"Games {start + 1}–{min(start + step, len(games))}",
                 games[start:start + step])
                for start in range(0, len(games), step)
            ]

        if self.mode == "header":
            # Grouped in first-appearance order, not alphabetically: a
            # tournament book follows the tournament, not the alphabet.
            order: list[str] = []
            buckets: dict[str, list] = {}
            for game in games:
                value = (game.headers.get(self.header) or "").strip() or "Other"
                if value not in buckets:
                    order.append(value)
                    buckets[value] = []
                buckets[value].append(game)
            return [(self.titles.get(k, k), buckets[k]) for k in order]

        raise ValueError(f"unknown chapter rule {self.mode!r}")
