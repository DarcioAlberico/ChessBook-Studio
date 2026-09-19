"""Reading side to move out of the words printed beside a diagram.

chessbook/SPEC.md §6.3 is blunt about it: an image carries the piece placement
and nothing else. Side to move is not a property of the picture, and no amount
of looking at the picture harder will produce it.

It is, however, almost always written down — under the diagram, in the running
text, or in a marker in the margin. A book that shows a position without saying
whose move it is has failed its reader, so the caption is not a fallback here,
it is the primary source. When a diagram is being read back out of an EPUB the
caption arrives as text from the markup rather than as pixels, which is why this
module parses strings and does no image work at all.

What it will not do is guess. A caption that does not say returns ``None``, and
the caller records side to move as defaulted rather than read. Presenting ``w``
as though it had been found in the book is the failure this whole module exists
to avoid.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import re
import unicodedata
from dataclasses import dataclass

__all__ = ["CaptionReading", "side_to_move_from_caption"]


@dataclass(frozen=True)
class CaptionReading:
    """Side to move, and the words it was read from."""

    value: str  # "w" or "b"
    evidence: str


#: Phrases that name the side to move, by language. Written as the two halves
#: they are made of — who, and what they do — because every language in the list
#: builds the phrase that way and spelling out the product would be hundreds of
#: lines that drift apart.
_WHITE = (
    "white", "brancas", "branco", "blancas", "blanc", "blancs", "les blancs",
    "weiss", "weiß", "wit", "bianco", "il bianco", "biały", "bialy", "vit",
    "hvid", "valkea", "белые",
)
_BLACK = (
    "black", "pretas", "preto", "negras", "negro", "noir", "noirs", "les noirs",
    "schwarz", "zwart", "nero", "il nero", "czarny", "svart", "sort", "musta",
    "чёрные", "черные",
)
#: Verbs of *moving*, and deliberately not verbs of winning.
#:
#: "White wins" says who won the game, which is a different fact from who is to
#: move and frequently the opposite of the one wanted — a caption under a
#: diagram in a lost position often names the eventual winner. Including it
#: read "White wins the game after a long endgame" as White to move.
_TO_MOVE = (
    "to move", "to play", "on move", "moves", "plays",
    "jogam", "joga", "a jogar", "no lance",
    "juegan", "juega", "mueven", "mueve", "al juego",
    "au trait", "joue", "jouent",
    "am zug", "zieht", "ziehen",
    "aan zet", "muove", "al tratto",
    "na posunie", "vid draget", "trekket", "siirtää",
    "ход",
)

# Diagrams are often marked with nothing but an arrow or a filled square, and a
# book that does that states the convention once, somewhere else. Both
# directions appear in the wild, so a bare marker is deliberately not read here:
# without the book's own key it is not evidence, and the key is not in the
# caption. A game result alone ("1-0") is not read either — it says who won,
# which is not who is to move.


def side_to_move_from_caption(caption: str) -> CaptionReading | None:
    """Find who is to move in *caption*, or ``None`` if it does not say.

    Returns ``None`` rather than a default on purpose. Every caller has to
    decide what to do with a caption that is silent, and handing them ``w``
    takes that decision away and hides that it was ever made.
    """
    if not caption:
        return None

    text = _flatten(caption)
    if not text:
        return None

    best: tuple[int, CaptionReading] | None = None
    for colour, value in ((_WHITE, "w"), (_BLACK, "b")):
        for who in colour:
            for what in _TO_MOVE:
                found = _find_phrase(text, who, what)
                if found is None:
                    continue
                position, evidence = found
                if best is None or position < best[0]:
                    best = (position, CaptionReading(value=value, evidence=evidence))
    return best[1] if best else None


def _flatten(caption: str) -> str:
    """Lower case, accents folded, punctuation reduced to single spaces.

    Accents are folded so that a caption typed without them still reads, which
    covers more real books than it ought to.
    """
    decomposed = unicodedata.normalize("NFKD", caption.lower())
    stripped = "".join(
        character for character in decomposed
        if not unicodedata.combining(character)
    )
    return re.sub(r"[^\wЀ-ӿ]+", " ", stripped).strip()


def _find_phrase(text: str, who: str, what: str) -> tuple[int, str] | None:
    """Locate "<who> ... <what>" in *text*, allowing a few words between.

    "White to move" and "White is to move" and "White, to play" are the same
    statement, so up to three words are tolerated in the gap. More than that
    and the two halves are probably in different sentences about different
    things.
    """
    who_flat = _flatten(who)
    what_flat = _flatten(what)
    pattern = re.compile(
        rf"\b{re.escape(who_flat)}\b(?:\s+\w+){{0,3}}?\s+\b{re.escape(what_flat)}\b"
    )
    match = pattern.search(text)
    if match is None:
        return None
    return match.start(), match.group(0)
